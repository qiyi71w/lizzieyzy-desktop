// A bucket of an S3-compatible object store (Cloudflare R2), reached at its S3 API endpoint with
// path-style addresses and AWS Signature Version 4. Used by tools/r2-release.mjs
// (docs/updates.md#the-website-mirror).

import { createHash, createHmac } from "node:crypto";
import fs from "node:fs";
import http from "node:http";
import https from "node:https";

const EMPTY_SHA256 = createHash("sha256").digest("hex");

const sha256 = (data) => createHash("sha256").update(data).digest("hex");
const hmac = (key, text) => createHmac("sha256", key).update(text, "utf8").digest();

/** `text` encoded as SigV4 requires: every byte but unreserved characters as %XX. */
const encode = (text) => encodeURIComponent(text).replace(/[!'()*]/g, (c) => `%${c.charCodeAt(0).toString(16).toUpperCase()}`);

const decodeXml = (text) => text.replace(/&(lt|gt|quot|apos|amp|#\d+|#x[\da-f]+);/gi, (_, name) => ({
  lt: "<", gt: ">", quot: "\"", apos: "'", amp: "&",
})[name.toLowerCase()] ?? String.fromCodePoint(Number(name[1].toLowerCase() === "x" ? `0${name.slice(1)}` : name.slice(1))));

const field = (xml, name) => {
  const found = new RegExp(`<${name}>([\\s\\S]*?)</${name}>`).exec(xml);
  return found ? decodeXml(found[1]) : null;
};

/**
 * The bucket `bucket` at `endpoint` (an `https://` or `http://` origin), signed in `region` with the
 * access key `accessKeyId` / `secretAccessKey`.
 *
 * Each call resolves to the response `{ status, headers, body }` (body a Buffer, empty for HEAD)
 * whatever its status, and rejects only when no response arrives.
 */
export function objectStore({ endpoint, bucket, region, accessKeyId, secretAccessKey }) {
  const origin = new URL(endpoint);
  if (!/^https?:$/.test(origin.protocol) || origin.pathname !== "/" || origin.search || origin.username) {
    throw new Error(`the object store endpoint ${endpoint} must be an http(s) origin without a path`);
  }
  const transport = origin.protocol === "https:" ? https : http;

  /** Sends `method` for `key` (null for the bucket) with `query`, `headers` and `body` (a Buffer, or
   *  `{ file, size, sha256 }` streamed from a file whose SHA-256 the store checks). */
  function send(method, key, { query = {}, headers = {}, body } = {}) {
    const path = `/${encode(bucket)}${key === null ? "" : `/${key.split("/").map(encode).join("/")}`}`;
    const pairs = Object.entries(query).map(([name, value]) => [encode(name), encode(String(value))]).sort(([a, x], [b, y]) =>
      (a < b ? -1 : a > b ? 1 : x < y ? -1 : x > y ? 1 : 0));
    const search = pairs.map(([name, value]) => `${name}=${value}`).join("&");
    const payload = Buffer.isBuffer(body) ? sha256(body) : body ? body.sha256 : EMPTY_SHA256;
    const time = new Date().toISOString().replace(/[-:]|\.\d{3}/g, "");
    const all = {
      ...Object.fromEntries(Object.entries(headers).map(([name, value]) => [name.toLowerCase(), String(value)])),
      host: origin.host,
      "x-amz-date": time,
      "x-amz-content-sha256": payload,
    };
    if (body) all["content-length"] = String(Buffer.isBuffer(body) ? body.length : body.size);
    const names = Object.keys(all).sort();
    const canonical = [method, path, search, names.map((name) => `${name}:${all[name].trim().replace(/\s+/g, " ")}\n`).join(""),
      names.join(";"), payload].join("\n");
    const scope = `${time.slice(0, 8)}/${region}/s3/aws4_request`;
    const signingKey = ["s3", "aws4_request"].reduce(hmac, hmac(hmac(`AWS4${secretAccessKey}`, time.slice(0, 8)), region));
    const signature = createHmac("sha256", signingKey)
      .update(["AWS4-HMAC-SHA256", time, scope, sha256(canonical)].join("\n"), "utf8").digest("hex");
    all.authorization = `AWS4-HMAC-SHA256 Credential=${accessKeyId}/${scope}, SignedHeaders=${names.join(";")}, Signature=${signature}`;
    return new Promise((resolve, reject) => {
      const request = transport.request({
        protocol: origin.protocol, hostname: origin.hostname, port: origin.port, method,
        path: search ? `${path}?${search}` : path, headers: all,
      }, (response) => {
        const chunks = [];
        response.on("data", (chunk) => chunks.push(chunk));
        response.on("end", () => resolve({ status: response.statusCode, headers: response.headers, body: Buffer.concat(chunks) }));
        response.on("error", reject);
      });
      request.setTimeout(120_000, () => request.destroy(new Error(`no response from ${origin.host} for 120 seconds`)));
      request.on("error", reject);
      if (Buffer.isBuffer(body)) request.end(body);
      else if (body) fs.createReadStream(body.file).on("error", (error) => request.destroy(error)).pipe(request);
      else request.end();
    });
  }

  /** `response` unless its status is not 2xx: then an error naming `what` and the store's error code. */
  const ok = (what, response) => {
    if (response.status >= 200 && response.status < 300) return response;
    const code = field(response.body.toString("utf8"), "Code");
    throw new Error(`${what} failed: HTTP ${response.status}${code ? ` ${code}` : ""}`);
  };

  return {
    /** Every object whose key starts with `prefix`: `[{ key, size }]`, read page by page. */
    async list(prefix = "") {
      const objects = [];
      let token = null;
      do {
        const query = { "list-type": 2, prefix, ...(token && { "continuation-token": token }) };
        const xml = ok(`listing ${bucket}/${prefix}`, await send("GET", null, { query })).body.toString("utf8");
        for (const [, item] of xml.matchAll(/<Contents>([\s\S]*?)<\/Contents>/g)) {
          objects.push({ key: field(item, "Key"), size: Number(field(item, "Size")) });
        }
        token = field(xml, "IsTruncated") === "true" ? field(xml, "NextContinuationToken") : null;
        if (field(xml, "IsTruncated") === "true" && !token) throw new Error(`listing ${bucket}/${prefix} gave no continuation token`);
      } while (token);
      return objects;
    },
    /** Object `key`: null when there is none, else `{ size, sha256, etag }` (`sha256` from its
     *  metadata as put() writes it). */
    async head(key) {
      const response = await send("HEAD", key);
      if (response.status === 404) return null;
      ok(`reading ${key}`, response);
      return { size: Number(response.headers["content-length"]), sha256: response.headers["x-amz-meta-sha256"] ?? null,
        etag: response.headers.etag, lastModified: response.headers["last-modified"] ?? null };
    },
    /** The bytes of object `key`, or null when there is none. */
    async get(key) {
      const response = await send("GET", key);
      if (response.status === 404) return null;
      return ok(`reading ${key}`, response).body;
    },
    /** Writes object `key` from `body` (as for send) with `headers`, its SHA-256 kept in its metadata;
     *  the store refuses a body that does not have that SHA-256. Returns the response, which may
     *  be a refusal (412 for a failed condition). */
    async put(key, body, headers = {}) {
      const digest = Buffer.isBuffer(body) ? sha256(body) : body.sha256;
      return send("PUT", key, { body, headers: { ...headers, "x-amz-meta-sha256": digest } });
    },
    /** Deletes object `key`; deleting an object that is not there succeeds. */
    async remove(key) {
      ok(`deleting ${key}`, await send("DELETE", key));
    },
    ok,
  };
}
