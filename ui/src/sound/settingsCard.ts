// 综合设置 > 对局与操作 > 落子声 (this product's own card): 播放落子声 (the same setting as the
// 设置 menu item), the volume and, for each of the three sounds, an imported WAV or MP3 file in
// place of the program's own. Edits are a draft until 保存设置; 试听 plays the draft.
import { state } from "../app";
import { chooseStoneSound } from "../contract/client";
import type { StoneSound, StoneSoundSettings } from "../contract/generated";
import { os } from "../design/theme";
import { button, groupTitle, row, switchRow } from "../engine/controls";
import type { PageSave } from "../engine/settingsSave";
import { product, registerProduct, t } from "../i18n";
import {
  builtInSound,
  configuredSound,
  customSound,
  followStoneSounds,
  loadSound,
  MAX_SECONDS,
  onStoneSoundStatus,
  previewSound,
  STONE_SOUNDS,
  stoneSoundStatus,
  stopPreview,
  type SoundFailure,
} from "./stoneSounds";
import { followByoyomiSounds } from "./byoyomiSounds";
import "./sound.css";

registerProduct({
  ZhCn: {
    stoneSoundTitle: "落子声",
    stoneSoundNote: "每种声音都可以换成自己的 WAV 或 MP3 文件，最长 3 秒。",
    stoneSoundVolume: "音量",
    stoneSoundStone: "普通落子",
    stoneSoundDeadStone: "提子",
    stoneSoundDeadStoneMore: "提三子及以上",
    stoneSoundDefault: "默认声音",
    stoneSoundUnavailable: "{0}：无法播放，正在使用默认声音",
    stoneSoundRejected: "未使用「{0}」：{1}",
    stoneSoundUnreadable: "无法读取这个文件。",
    stoneSoundUnsupported: "只能使用 WAV 或 MP3 文件。",
    stoneSoundTooLarge: "文件不能超过 4 MB。",
    stoneSoundUndecodable: "无法播放这个文件。",
    stoneSoundTooLong: "最长 3 秒，这个文件有 {0} 秒。",
    stoneSoundPreview: "试听",
    stoneSoundChoose: "选择文件…",
    stoneSoundReset: "恢复默认",
    stoneSoundFor: "{0}：{1}",
    stoneSoundChooseTitle: "选择落子声文件",
    stoneSoundFilter: "音频文件 (*.wav, *.mp3)",
  },
  ZhTw: {
    stoneSoundTitle: "落子聲",
    stoneSoundNote: "每種聲音都可以換成自己的 WAV 或 MP3 檔案，最長 3 秒。",
    stoneSoundVolume: "音量",
    stoneSoundStone: "普通落子",
    stoneSoundDeadStone: "提子",
    stoneSoundDeadStoneMore: "提三子及以上",
    stoneSoundDefault: "預設聲音",
    stoneSoundUnavailable: "{0}：無法播放，正在使用預設聲音",
    stoneSoundRejected: "未使用「{0}」：{1}",
    stoneSoundUnreadable: "無法讀取這個檔案。",
    stoneSoundUnsupported: "只能使用 WAV 或 MP3 檔案。",
    stoneSoundTooLarge: "檔案不能超過 4 MB。",
    stoneSoundUndecodable: "無法播放這個檔案。",
    stoneSoundTooLong: "最長 3 秒，這個檔案有 {0} 秒。",
    stoneSoundPreview: "試聽",
    stoneSoundChoose: "選擇檔案…",
    stoneSoundReset: "恢復預設",
    stoneSoundFor: "{0}：{1}",
    stoneSoundChooseTitle: "選擇落子聲檔案",
    stoneSoundFilter: "音訊檔案 (*.wav, *.mp3)",
  },
  EnUs: {
    stoneSoundTitle: "Stone sounds",
    stoneSoundNote: "Each sound can be replaced with your own WAV or MP3 file of up to 3 seconds.",
    stoneSoundVolume: "Volume",
    stoneSoundStone: "Move",
    stoneSoundDeadStone: "Capture",
    stoneSoundDeadStoneMore: "Capture of 3 or more stones",
    stoneSoundDefault: "Default sound",
    stoneSoundUnavailable: "{0}: can't be played, using the default sound",
    stoneSoundRejected: "“{0}” not used: {1}",
    stoneSoundUnreadable: "The file can't be read.",
    stoneSoundUnsupported: "Only WAV and MP3 files can be used.",
    stoneSoundTooLarge: "The file must not be larger than 4 MB.",
    stoneSoundUndecodable: "The file can't be played.",
    stoneSoundTooLong: "Sounds can be up to 3 seconds; this file is {0} seconds.",
    stoneSoundPreview: "Preview",
    stoneSoundChoose: "Choose file…",
    stoneSoundReset: "Reset",
    stoneSoundFor: "{0}: {1}",
    stoneSoundChooseTitle: "Choose a stone sound file",
    stoneSoundFilter: "Audio files (*.wav, *.mp3)",
  },
  JaJp: {
    stoneSoundTitle: "着手音",
    stoneSoundNote: "それぞれの音を 3 秒以内の WAV または MP3 ファイルに置き換えられます。",
    stoneSoundVolume: "音量",
    stoneSoundStone: "通常の着手",
    stoneSoundDeadStone: "石を取る",
    stoneSoundDeadStoneMore: "3 子以上を取る",
    stoneSoundDefault: "既定の音",
    stoneSoundUnavailable: "{0}：再生できないため、既定の音を使用しています",
    stoneSoundRejected: "「{0}」は使用しません：{1}",
    stoneSoundUnreadable: "ファイルを読み込めません。",
    stoneSoundUnsupported: "使用できるのは WAV と MP3 ファイルだけです。",
    stoneSoundTooLarge: "ファイルは 4 MB 以下にしてください。",
    stoneSoundUndecodable: "このファイルは再生できません。",
    stoneSoundTooLong: "3 秒以内にしてください（このファイルは {0} 秒です）。",
    stoneSoundPreview: "試聴",
    stoneSoundChoose: "ファイルを選択…",
    stoneSoundReset: "既定に戻す",
    stoneSoundFor: "{0}：{1}",
    stoneSoundChooseTitle: "着手音のファイルを選択",
    stoneSoundFilter: "オーディオファイル (*.wav, *.mp3)",
  },
  KoKr: {
    stoneSoundTitle: "착수 소리",
    stoneSoundNote: "각 소리를 3초 이하의 WAV 또는 MP3 파일로 바꿀 수 있습니다.",
    stoneSoundVolume: "음량",
    stoneSoundStone: "일반 착수",
    stoneSoundDeadStone: "돌 따냄",
    stoneSoundDeadStoneMore: "3점 이상 따냄",
    stoneSoundDefault: "기본 소리",
    stoneSoundUnavailable: "{0}: 재생할 수 없어 기본 소리를 사용합니다",
    stoneSoundRejected: "“{0}” 사용 안 함: {1}",
    stoneSoundUnreadable: "파일을 읽을 수 없습니다.",
    stoneSoundUnsupported: "WAV 또는 MP3 파일만 사용할 수 있습니다.",
    stoneSoundTooLarge: "파일은 4MB를 넘을 수 없습니다.",
    stoneSoundUndecodable: "이 파일은 재생할 수 없습니다.",
    stoneSoundTooLong: "최대 3초까지 가능하며 이 파일은 {0}초입니다.",
    stoneSoundPreview: "미리 듣기",
    stoneSoundChoose: "파일 선택…",
    stoneSoundReset: "기본값으로",
    stoneSoundFor: "{0}: {1}",
    stoneSoundChooseTitle: "착수 소리 파일 선택",
    stoneSoundFilter: "오디오 파일 (*.wav, *.mp3)",
  },
  ThTh: {
    stoneSoundTitle: "เสียงวางหมาก",
    stoneSoundNote: "เปลี่ยนแต่ละเสียงเป็นไฟล์ WAV หรือ MP3 ของคุณเองได้ ยาวไม่เกิน 3 วินาที",
    stoneSoundVolume: "ระดับเสียง",
    stoneSoundStone: "วางหมากทั่วไป",
    stoneSoundDeadStone: "จับกินหมาก",
    stoneSoundDeadStoneMore: "จับกินตั้งแต่ 3 เม็ด",
    stoneSoundDefault: "เสียงเริ่มต้น",
    stoneSoundUnavailable: "{0}: เล่นไม่ได้ จึงใช้เสียงเริ่มต้น",
    stoneSoundRejected: "ไม่ได้ใช้ “{0}”: {1}",
    stoneSoundUnreadable: "อ่านไฟล์ไม่ได้",
    stoneSoundUnsupported: "ใช้ได้เฉพาะไฟล์ WAV และ MP3",
    stoneSoundTooLarge: "ไฟล์ต้องมีขนาดไม่เกิน 4 MB",
    stoneSoundUndecodable: "เล่นไฟล์นี้ไม่ได้",
    stoneSoundTooLong: "ยาวได้ไม่เกิน 3 วินาที ไฟล์นี้ยาว {0} วินาที",
    stoneSoundPreview: "ฟังตัวอย่าง",
    stoneSoundChoose: "เลือกไฟล์…",
    stoneSoundReset: "คืนค่าเริ่มต้น",
    stoneSoundFor: "{0}: {1}",
    stoneSoundChooseTitle: "เลือกไฟล์เสียงวางหมาก",
    stoneSoundFilter: "ไฟล์เสียง (*.wav, *.mp3)",
  },
});

const NAMES: Record<StoneSound, string> = { Stone: "stoneSoundStone", DeadStone: "stoneSoundDeadStone", DeadStoneMore: "stoneSoundDeadStoneMore" };
const FIELDS = { Stone: "stone", DeadStone: "deadStone", DeadStoneMore: "deadStoneMore" } as const;
const FAILURES: Record<SoundFailure, string> = {
  unreadable: "stoneSoundUnreadable",
  unsupported: "stoneSoundUnsupported",
  tooLarge: "stoneSoundTooLarge",
  undecodable: "stoneSoundUndecodable",
};

/** The file name at the end of `path`: after its last `/`, on Windows also `\` (a Linux or macOS
 *  name may hold a backslash). */
export function soundFileName(path: string): string {
  const cut = os === "windows" ? Math.max(path.lastIndexOf("/"), path.lastIndexOf("\\")) : path.lastIndexOf("/");
  return path.slice(cut + 1);
}

/** The file at `path` loaded for 试听, or why it cannot be a 落子声 or 读秒声. The length is
 *  compared as decoded and shown rounded up to a tenth, so a refused file never reads as 3.0 s. */
export async function checkSound(path: string): Promise<{ url: string } | { refused: string }> {
  const loaded = await loadSound(path);
  if (typeof loaded === "string") return { refused: product(FAILURES[loaded]) };
  if (loaded.seconds > MAX_SECONDS) {
    URL.revokeObjectURL(loaded.url);
    return { refused: product("stoneSoundTooLong", (Math.ceil(loaded.seconds * 10 - 1e-6) / 10).toFixed(1)) };
  }
  return { url: loaded.url };
}

/** Adds the 落子声 card to the 对局与操作 page. `save` waits for files still being checked,
 *  checks the files chosen in this dialog again (they may have changed since), then sends the
 *  edits with 保存设置; it is false when a file was refused or a command failed.
 *  `closed` stops a preview and drops the draft's loaded files. */
export function buildStoneSoundSettings(host: HTMLElement): {
  save: (saving: PageSave) => Promise<boolean>;
  /** Brings the first sound refused by the last `save` into view, once its page shows. */
  showRefusal: () => void;
  closed: () => void;
} {
  const settings = state.view!.settings;
  const draft: StoneSoundSettings = structuredClone(settings.stone_sounds);
  /** Files chosen in this dialog, loaded for 试听, by sound. */
  const chosen = new Map<StoneSound, { path: string; url: string }>();
  /** Choices whose file is still being checked. */
  const pending = new Set<Promise<void>>();
  let closed = false;
  const committed = (sound: StoneSound) => customSound(state.view?.settings.stone_sounds ?? settings.stone_sounds, sound);
  const drop = (sound: StoneSound) => {
    const previous = chosen.get(sound);
    if (previous) URL.revokeObjectURL(previous.url);
    chosen.delete(sound);
  };

  groupTitle(host, product("stoneSoundTitle"), product("stoneSoundNote"));
  const play = switchRow(host, t("Menu.playSound"), "", settings.play_sound);
  play.input.dataset.key = "settings.stoneSound.play";

  const volume = document.createElement("input");
  volume.type = "range";
  volume.min = "0";
  volume.max = "100";
  volume.step = "1";
  volume.value = String(draft.volume);
  volume.dataset.key = "settings.stoneSound.volume";
  volume.setAttribute("aria-label", product("stoneSoundVolume"));
  const volumeText = document.createElement("output");
  volumeText.className = "stone-sound-percent";
  const showVolume = () => {
    volumeText.textContent = `${volume.value}%`;
    volume.setAttribute("aria-valuetext", `${volume.value}%`);
  };
  volume.oninput = () => {
    draft.volume = Number(volume.value);
    showVolume();
  };
  showVolume();
  row(host, product("stoneSoundVolume"), "", volume, volumeText).classList.add("stone-sound-volume");

  /** The URL 试听 plays for `sound` under the draft. */
  const draftUrl = (sound: StoneSound): string => {
    const custom = customSound(draft, sound);
    if (!custom) return builtInSound(sound);
    const picked = chosen.get(sound);
    if (picked?.path === custom.path) return picked.url;
    return configuredSound(sound) ?? builtInSound(sound);
  };

  const slots: { show: () => void; recheck: () => Promise<"usable" | "refused" | "changed">; choose: HTMLButtonElement }[] = [];
  let refused: HTMLButtonElement | undefined;
  for (const sound of STONE_SOUNDS) {
    const field = FIELDS[sound];
    const name = product(NAMES[sound]);
    /** Counts choices and resets, so a check that ends late does not undo a later one. */
    let picks = 0;
    const preview = button(product("stoneSoundPreview"), () => previewSound(draftUrl(sound), draft.volume));
    const choose = button(product("stoneSoundChoose"), () => {
      const choice = pick();
      pending.add(choice);
      void choice.finally(() => pending.delete(choice));
    });
    const reset = button(product("stoneSoundReset"), () => {
      picks++;
      draft[field] = null;
      rejected = null;
      show();
      choose.focus();
    });
    for (const [control, key, action] of [[preview, "preview", "stoneSoundPreview"], [choose, "choose", "stoneSoundChoose"], [reset, "reset", "stoneSoundReset"]] as const) {
      control.type = "button";
      control.dataset.key = `settings.stoneSound.${field}.${key}`;
      control.setAttribute("aria-label", product("stoneSoundFor", name, product(action)));
    }
    const line = row(host, name, product("stoneSoundDefault"), preview, choose, reset);
    line.classList.add("stone-sound-slot");
    line.dataset.key = `settings.stoneSound.${field}`;
    // Under the name: why a chosen file was not taken (until the sound changes again), then what
    // plays.
    const status = line.querySelector<HTMLElement>(".ds-row-sub")!;
    status.setAttribute("role", "status");
    status.dataset.key = `settings.stoneSound.${field}.status`;
    const refusal = document.createElement("span");
    refusal.className = "stone-sound-rejected";
    const current = document.createElement("span");
    status.replaceChildren(refusal, current);
    let rejected: string | null = null;
    const show = () => {
      const custom = customSound(draft, sound);
      const unavailable = !!custom && custom.path === committed(sound)?.path && stoneSoundStatus(sound) === "unavailable";
      refusal.textContent = rejected ?? "";
      current.textContent = !custom ? product("stoneSoundDefault") : unavailable ? product("stoneSoundUnavailable", custom.name) : custom.name;
      current.classList.toggle("stone-sound-unavailable", unavailable);
      reset.disabled = !custom;
    };
    const pick = async () => {
      const mine = ++picks;
      const path = await chooseStoneSound(product("stoneSoundChooseTitle"), product("stoneSoundFilter"));
      if (!path || mine !== picks || closed) return;
      const checked = await checkSound(path);
      if (mine !== picks || closed) {
        if ("url" in checked) URL.revokeObjectURL(checked.url);
        return;
      }
      if ("refused" in checked) {
        rejected = product("stoneSoundRejected", soundFileName(path), checked.refused);
        show();
        return;
      }
      drop(sound);
      chosen.set(sound, { path, url: checked.url });
      draft[field] = { path, name: soundFileName(path) };
      rejected = null;
      show();
    };
    /** A file chosen in this dialog, checked again before it is saved; a refused one gives way to
     *  the saved sound. A sound changed meanwhile keeps that later change, for the next 确定. */
    const recheck = async () => {
      const custom = customSound(draft, sound);
      if (!custom || custom.path === committed(sound)?.path) return "usable";
      const mine = picks;
      const checked = await checkSound(custom.path);
      if ("url" in checked) URL.revokeObjectURL(checked.url);
      if (mine !== picks) return "changed";
      if ("url" in checked) return "usable";
      picks++;
      drop(sound);
      draft[field] = structuredClone(committed(sound));
      rejected = product("stoneSoundRejected", custom.name, checked.refused);
      show();
      return "refused";
    };
    slots.push({ show, recheck, choose });
    show();
  }
  const stopFollowing = onStoneSoundStatus(() => slots.forEach((slot) => slot.show()));

  return {
    save: async (saving) => {
      await Promise.all(pending);
      refused = undefined;
      let usable = true;
      for (const slot of slots) {
        const checked = await slot.recheck();
        if (checked === "refused") refused ??= slot.choose;
        usable &&= checked === "usable";
      }
      const now = state.view?.settings;
      // Nothing is saved once the dialog was cancelled while files were being checked.
      if (!usable || !now || closed) return false;
      // The step that can refuse goes first, so a refusal leaves 播放落子声 as it was too.
      if (JSON.stringify(draft) !== JSON.stringify(now.stone_sounds)) {
        const renewed = new Set(STONE_SOUNDS.filter((sound) => {
          const custom = customSound(draft, sound);
          return !!custom && custom.path !== committed(sound)?.path;
        }));
        // The card's own name: the volume and the three sounds are its settings.
        const sent = await saving.send({ type: "SetStoneSounds", settings: draft }, [product("stoneSoundTitle")]);
        if (sent === "failed") return false;
        if (sent === "saved") {
          const latest = state.view?.settings ?? now;
          const renewedPaths = new Set(
            [...renewed].map((sound) => customSound(latest.stone_sounds, sound)?.path).filter((path): path is string => !!path),
          );
          followStoneSounds(latest.stone_sounds, renewed);
          if (renewedPaths.size) followByoyomiSounds(latest.byoyomi_sounds, new Set(), renewedPaths);
        }
      }
      if (closed) return false;
      if (play.input.checked !== (state.view?.settings ?? now).play_sound
        && (await saving.send({ type: "SetPlaySound", enabled: play.input.checked }, saving.edited(play.input))) === "failed") return false;
      return true;
    },
    showRefusal: () => refused?.focus(),
    closed: () => {
      closed = true;
      stopFollowing();
      stopPreview();
      for (const sound of STONE_SOUNDS) drop(sound);
    },
  };
}
