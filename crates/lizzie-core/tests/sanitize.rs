use lizzie_core::sanitize::{sanitize, FAILURE_MARKER};

// Observable PersistenceSanitizerTest expectations. Java-only ExportSanitizer
// object/URL policy tests are out of scope; Utils.splitCommand assertions are
// replaced with their explicit resulting string inputs below.
fn assert_cases(cases: &[(&str, &str)]) {
    for &(input, expected) in cases {
        assert_eq!(sanitize(input), expected, "input: {input:?}");
    }
}

#[test]
fn quoted_flags_and_control_characters_use_launch_argument_boundaries() {
    for flag in ["-pw", "\"-pw\"", "'-pw'"] {
        for value in ["CANARY&SUFFIX;END", "CANARY\tSUFFIX", "CANARY\nSUFFIX"] {
            assert_cases(&[(
                &format!("plink {flag} {value} -P 22"),
                &format!("plink {flag} <redacted> -P 22"),
            )]);
        }
    }
}

#[test]
fn plink_passwords_are_whole_arguments_rather_than_query_values() {
    for value in [
        "CANARY_PW_SIMPLE",
        "\"CANARY_PW_SPACE tail\"",
        "'CANARY_PW_SINGLE tail'",
        "CANARY_PW_SPECIAL&suffix;end,rest}final",
        "\"CANARY_PW_ESCAPED\\\" suffix\"",
        "CANARY_PW_PREFIX\" spaced suffix\"",
        "CANARY_PW_ESCAPED\\ suffix",
    ] {
        assert_cases(&[(
            &format!("command=plink user@host -P 22 -pw {value} ./start-engine.sh"),
            "command=plink user@host -P 22 -pw <redacted> ./start-engine.sh",
        )]);
    }
    assert_cases(&[("plink -pwfile file.txt -P 22", "plink -pwfile file.txt -P 22")]);
}

#[test]
fn ordinary_credential_fields_preserve_following_diagnostic_context() {
    assert_cases(&[(
        "token=CANARY_TOKEN password=CANARY_PASSWORD stage=install status=failed",
        "token=<redacted> password=<redacted> stage=install status=failed",
    )]);
}

#[test]
fn contribution_password_assignments_cover_raw_split_and_rendered_forms() {
    assert_cases(&[
        (
            "katago contribute -override-config \"password=CANARY_CONTRIB space&suffix;end\",\"maxSimultaneousGames=1\"",
            "katago contribute -override-config \"password=<redacted>\",\"maxSimultaneousGames=1\"",
        ),
        (
            "password=CANARY_CONTRIB space&suffix;end,maxSimultaneousGames=1",
            "password=<redacted>,maxSimultaneousGames=1",
        ),
        (
            "maxSimultaneousGames=1,password=CANARY_CONTRIB space&suffix;end",
            "maxSimultaneousGames=1,password=<redacted>",
        ),
        (
            "threads=4,password=CANARY_CONTRIB space&suffix;end,maxSimultaneousGames=1",
            "threads=4,password=<redacted>,maxSimultaneousGames=1",
        ),
        (
            "\"katago\" \"contribute\" \"-override-config\" \"password=CANARY_CONTRIB space&suffix;end,maxSimultaneousGames=1\"",
            "\"katago\" \"contribute\" \"-override-config\" \"password=<redacted>,maxSimultaneousGames=1\"",
        ),
        (
            "-override-config \"maxSimultaneousGames=1,rules=chinese\"",
            "-override-config \"maxSimultaneousGames=1,rules=chinese\"",
        ),
        (
            "-override-config \"maxSimultaneousGames=1\",\"rules=chinese\"",
            "-override-config \"maxSimultaneousGames=1\",\"rules=chinese\"",
        ),
    ]);
}

#[test]
fn contribution_password_supports_spaces_punctuation_and_quote_escapes() {
    assert_cases(&[
        (r#""password=CANARY\"quote suffix""#, r#""password=<redacted>""#),
        (r#""password=CANARY'single quote suffix""#, r#""password=<redacted>""#),
        ("'password=CANARY single quote suffix'", "'password=<redacted>'"),
        (r"'password=CANARY\'single quote suffix'", "'password=<redacted>'"),
        (r#"'password=CANARY\"double quote suffix'"#, "'password=<redacted>'"),
        (r#""password=CANARY\\path suffix""#, r#""password=<redacted>""#),
        (
            "\"password=CANARY space&suffix;end#foo!bar?baz=123\"",
            "\"password=<redacted>\"",
        ),
        (
            "password=CANARY space&suffix;end#foo!bar?baz=123,maxSimultaneousGames=1",
            "password=<redacted>,maxSimultaneousGames=1",
        ),
        (
            "maxSimultaneousGames=1,password=CANARY space&suffix;end#foo!bar?baz=123",
            "maxSimultaneousGames=1,password=<redacted>",
        ),
    ]);
}

#[test]
fn pw_assignments_and_arguments_do_not_break_pw_flags() {
    assert_cases(&[
        (
            "katago contribute -override-config \"pw=CANARY_PW space&suffix;end\",\"maxSimultaneousGames=1\"",
            "katago contribute -override-config \"pw=<redacted>\",\"maxSimultaneousGames=1\"",
        ),
        (
            "\"katago\" \"contribute\" \"-override-config\" \"pw=CANARY_PW space&suffix;end,maxSimultaneousGames=1\"",
            "\"katago\" \"contribute\" \"-override-config\" \"pw=<redacted>,maxSimultaneousGames=1\"",
        ),
        (
            "pw=CANARY_PW space&suffix;end,maxSimultaneousGames=1",
            "pw=<redacted>,maxSimultaneousGames=1",
        ),
        (
            "maxSimultaneousGames=1,pw=CANARY_PW space&suffix;end",
            "maxSimultaneousGames=1,pw=<redacted>",
        ),
        ("plink -pw \"CANARY_PW_SPACE tail\" -P 22", "plink -pw <redacted> -P 22"),
        ("plink -pwfile file.txt -P 22", "plink -pwfile file.txt -P 22"),
    ]);
}

#[test]
fn encoded_credential_forms_are_redacted_without_copying_canaries() {
    assert_cases(&[
        ("Bearer CANARY_BARE_BEARER_01", "Bearer <redacted>"),
        (
            r#"payload={\"password\":\"CANARY_ESCAPED_PASSWORD_02\"}"#,
            r#"payload={"password":"<redacted>"}"#,
        ),
        (
            r"Authorization\u003a Bearer CANARY_UNICODE_COLON_03",
            "Authorization: <redacted>",
        ),
        (r"password\u003dCANARY_UNICODE_EQUAL_04", "password=<redacted>"),
        (
            r#"payload={"password":"prefix\"CANARY_RAW_QUOTED_SUFFIX_05"}"#,
            r#"payload={"password":"<redacted>"}"#,
        ),
        (
            r#"payload={\"password\":\"prefix\\\"CANARY_EMBEDDED_QUOTED_SUFFIX_06\"}"#,
            r#"payload={"password":"<redacted>"}"#,
        ),
        (r"passw\u006frd=CANARY_UNICODE_NAME_07", "password=<redacted>"),
        (r"passw\\u006frd=CANARY_DOUBLE_UNICODE_NAME_08", "password=<redacted>"),
        (
            "body=password%3DCANARY_PERCENT_PASSWORD_09",
            "body=password%3D<redacted>",
        ),
        ("body=%70assword=CANARY_PERCENT_KEY_10", "body=%70assword=<redacted>"),
        ("body=token%253DCANARY_PERCENT_DOUBLE_11", "body=token%253D<redacted>"),
        (
            "body=passw%4Frd%3dCANARY_PERCENT_MIXED_HEX_12",
            "body=passw%4Frd%3d<redacted>",
        ),
        (
            "body=password%252525253DCANARY_PERCENT_OVERDEPTH_ASSIGNMENT_13",
            "body=password%252525253D<redacted>",
        ),
        (
            "body=%2525252570assword=CANARY_PERCENT_OVERDEPTH_KEY_14",
            "body=%2525252570assword=<redacted>",
        ),
        (
            "body=passw%254Frd%252525253dCANARY_PERCENT_OVERDEPTH_MIXED_HEX_15",
            "body=passw%254Frd%252525253d<redacted>",
        ),
        (
            "Authorization%252525253A Bearer CANARY_PERCENT_OVERDEPTH_HEADER_16",
            "Authorization%252525253A <redacted>",
        ),
        (
            "engine.exe --api-key CANARY_CLI_API_KEY gtp",
            "engine.exe --api-key <redacted> gtp",
        ),
        (
            "engine.exe --api-key 'CANARY_CLI_QUOTED_KEY with spaces' gtp",
            "engine.exe --api-key <redacted> gtp",
        ),
        (
            "body=opaque%2525252520token=CANARY_PERCENT_OVERDEPTH_BOUNDARY_17",
            "body=opaque%2525252520token=<redacted>",
        ),
    ]);
}

#[test]
fn percent_matching_preserves_encoded_prefix_and_never_rewrites_value() {
    assert_cases(&[
        (
            "body=password%3DCANARY_PERCENT_PASSWORD_09",
            "body=password%3D<redacted>",
        ),
        ("body=%70assword=CANARY_PERCENT_KEY_10", "body=%70assword=<redacted>"),
        ("body=token%253DCANARY_PERCENT_DOUBLE_11", "body=token%253D<redacted>"),
        (
            "body=passw%4Frd%3dCANARY_PERCENT_MIXED_HEX_12",
            "body=passw%4Frd%3d<redacted>",
        ),
        (
            "body=secret%2525253DCANARY_PERCENT_MAX_DEPTH",
            "body=secret%2525253D<redacted>",
        ),
        (
            "body=password%252525253DCANARY_PERCENT_OVERDEPTH_ASSIGNMENT_13",
            "body=password%252525253D<redacted>",
        ),
        (
            "body=%2525252570assword=CANARY_PERCENT_OVERDEPTH_KEY_14",
            "body=%2525252570assword=<redacted>",
        ),
        (
            "body=passw%254Frd%252525253dCANARY_PERCENT_OVERDEPTH_MIXED_HEX_15",
            "body=passw%254Frd%252525253d<redacted>",
        ),
        (
            "Authorization%252525253A Bearer CANARY_PERCENT_OVERDEPTH_HEADER_16",
            "Authorization%252525253A <redacted>",
        ),
        (
            "body=opaque%2525252520token=CANARY_PERCENT_OVERDEPTH_BOUNDARY_17",
            "body=opaque%2525252520token=<redacted>",
        ),
        (
            r#"body=%22password%22%3A"two words"&stage=done"#,
            r#"body=%22password%22%3A"<redacted>"&stage=done"#,
        ),
        (
            "body=token%3D'escaped\\' suffix'&stage=done",
            "body=token%3D'<redacted>'&stage=done",
        ),
        ("body=token%3D\"unterminated suffix", "body=token%3D\"<redacted>\""),
        ("Cookie%3A a=x; b=y\r\nstage=done", "Cookie%3A <redacted>\r\nstage=done"),
        ("body=token%3D&stage=done", "body=token%3D&stage=done"),
    ]);
}

#[test]
fn percent_scan_limit_fails_closed_without_exposing_the_value() {
    let at_scan_limit = format!("%{}3D", "25".repeat(63));
    let beyond_scan_limit = format!("%{}3D", "25".repeat(64));
    assert_cases(&[
        (
            &format!("body=token{at_scan_limit}CANARY"),
            &format!("body=token{at_scan_limit}<redacted>"),
        ),
        (
            &format!("body=token{beyond_scan_limit}CANARY_PERCENT_BEYOND_SCAN_LIMIT_18"),
            FAILURE_MARKER,
        ),
        (&format!("opaque={beyond_scan_limit}CANARY"), FAILURE_MARKER),
    ]);
}

#[test]
fn noncredential_percent_encoding_is_preserved_and_url_policy_is_unchanged() {
    for ordinary in [
        "progress=90%25 note=hello%20world code=%7Bplain%7D",
        "opaque=%2525252541",
        "https://example.invalid/a%2Fb?q=keep%20me",
    ] {
        assert_cases(&[(ordinary, ordinary)]);
    }
}

#[test]
fn credential_syntax_and_names_cover_all_persistence_patterns() {
    assert_cases(&[
        ("", ""),
        (
            "ordinary engine output stage=install status=failed",
            "ordinary engine output stage=install status=failed",
        ),
        ("--password \"two words\" gtp", "--password <redacted> gtp"),
        ("-token secret gtp", "-token <redacted> gtp"),
        ("/pw x gtp", "/pw <redacted> gtp"),
        (r#"{"password":"x"}"#, r#"{"password":"<redacted>"}"#),
        ("password=x", "password=<redacted>"),
        ("a,token=x,b", "a,token=<redacted>,b"),
        (
            "Authorization: Bearer abc\nnext=visible",
            "Authorization: <redacted>\nnext=visible",
        ),
        (
            "Proxy-Authorization = Unknown scheme credential",
            "Proxy-Authorization = <redacted>",
        ),
        ("Cookie: a=x; b=y", "Cookie: <redacted>"),
        ("Set-Cookie: a=x; HttpOnly", "Set-Cookie: <redacted>"),
        ("https://user:pass@host/path", "https://<redacted>@host/path"),
        (
            "https://host/path?api_key=x&stage=done",
            "https://host/path?api_key=<redacted>&stage=done",
        ),
        (
            "https://host/path?key=x&stage=done",
            "https://host/path?key=<redacted>&stage=done",
        ),
        ("Bearer abc", "Bearer <redacted>"),
        ("Basic dXNlcg==", "Basic <redacted>"),
        (
            r"\u0022password\u0022\u003a\u0022two words\u0022",
            r#""password":"<redacted>""#,
        ),
        (
            r"runLabel=run$archive\segment,password=CANARY secret,maxSimultaneousGames=1",
            r"runLabel=run$archive\segment,password=<redacted>,maxSimultaneousGames=1",
        ),
    ]);
    for name in [
        "pw",
        "password",
        "passwd",
        "token",
        "secret",
        "connectPassword",
        "zhizi-account-token",
        "zz-socketio-token",
        "machinekey",
        "machine-key",
        "machine_key",
        "apikey",
        "api-key",
        "api_key",
        "xapikey",
        "x-api-key",
        "x_api_key",
        "accesstoken",
        "access-token",
        "access_token",
        "xaccesstoken",
        "x-access-token",
        "x_access_token",
        "refreshtoken",
        "refresh-token",
        "refresh_token",
        "clientsecret",
        "client-secret",
        "client_secret",
    ] {
        assert_cases(&[
            (&format!("{name}=CANARY"), &format!("{name}=<redacted>")),
            (
                &format!("--{name} \"two words\" gtp"),
                &format!("--{name} <redacted> gtp"),
            ),
            (
                &format!("{}=CANARY", name.to_ascii_uppercase()),
                &format!("{}=<redacted>", name.to_ascii_uppercase()),
            ),
        ]);
    }
}

#[test]
fn canonicalization_is_bounded_and_preserves_unrecognized_escapes() {
    let slashes = "\\".repeat(1 << 16);
    assert_cases(&[
        (&format!("ordinary={slashes}u0041"), FAILURE_MARKER),
        (r"ordinary=\u2603", r"ordinary=\u2603"),
        (r"ordinary=\u00zz", r"ordinary=\u00zz"),
        (r"ordinary=\path", r"ordinary=\path"),
        ("分析 %E4%B8%AD stage=done", "分析 %E4%B8%AD stage=done"),
    ]);
}

// Java also decoded these whenever the text held `\"`, `\'`, `\u` or `\U`, even with no
// credential in it: `\\wsl.localhost\Ubuntu` became `\wsl.localhost\Ubuntu`.
#[test]
fn noncredential_paths_and_escapes_are_kept_as_written() {
    for written in [
        r"\\wsl.localhost\Ubuntu\x",
        r"C:\Users\a\katago.exe",
        r"\\server\share\u0041",
        r#"{"command":"C:\\Users\\a\\katago.exe gtp","logDir":"\\\\wsl.localhost\\Ubuntu"}"#,
        r#"katago.exe -config \"C:\Program Files\x.cfg\" gtp"#,
    ] {
        assert_cases(&[(written, written)]);
    }
}

#[test]
fn credentials_beside_paths_are_masked_and_the_paths_kept_as_written() {
    assert_cases(&[
        (
            r"katago.exe gtp -config C:\Users\a\k.cfg -override-config logDir=\\wsl.localhost\Ubuntu\logs,password=CANARY_PW",
            r"katago.exe gtp -config C:\Users\a\k.cfg -override-config logDir=\\wsl.localhost\Ubuntu\logs,password=<redacted>",
        ),
        (
            r"plink -pw CANARY_PW user@host \\server\Users\katago.exe gtp",
            r"plink -pw <redacted> user@host \\server\Users\katago.exe gtp",
        ),
        (
            r"body=password%3DCANARY_PCT logDir=\\wsl.localhost\Ubuntu",
            r"body=password%3D<redacted> logDir=\\wsl.localhost\Ubuntu",
        ),
        (
            r"body=%70assword=CANARY_PCT path=\\server\share\u0041",
            r"body=%70assword=<redacted> path=\\server\share\u0041",
        ),
    ]);
}

// A credential found only after decoding escapes is masked in the decoded text, as in Java.
#[test]
fn credentials_hidden_behind_escapes_are_masked_in_the_decoded_text() {
    assert_cases(&[
        (
            r#"payload={\"password\":\"CANARY_JSON\"} logDir=\\wsl.localhost\Ubuntu"#,
            r#"payload={"password":"<redacted>"} logDir=\wsl.localhost\Ubuntu"#,
        ),
        (
            r"passw\u006frd=CANARY_ESCAPED logDir=\\wsl.localhost\Ubuntu",
            r"password=<redacted> logDir=\wsl.localhost\Ubuntu",
        ),
        (
            r"--token CANARY_WRITTEN passw\u006frd=CANARY_ESCAPED \\server\share",
            r"--token <redacted> password=<redacted> \server\share",
        ),
    ]);
}

// Expected outputs are Java's (both upstream Java versions alike) for the same inputs.
#[test]
fn a_credential_exposed_after_several_decoding_passes_is_masked_beside_a_path() {
    let input = format!(r"\\srv\share passw{}u006frd=CANARY_MULTI", "\\".repeat(8));
    let output = sanitize(&input);
    assert!(!output.contains("CANARY"), "{output}");
    assert_eq!(output, r"\srv\share password=<redacted>");
}

#[test]
fn escaped_delimiters_beside_a_path_still_mask_the_value() {
    for (input, expected) in [
        (r"password\u003dCANARY_EQ \\srv", r"password=<redacted> \srv"),
        (r#"password\"=\"CANARY_QEQ\" \\srv"#, r#"password"="<redacted>" \srv"#),
        (r"--t\u006fken CANARY_FLAG \\srv", r"--token <redacted> \srv"),
        (r"Authorizati\u006fn: Bearer CANARY_HDR \\srv", "Authorization: <redacted>"),
    ] {
        let output = sanitize(input);
        assert!(!output.contains("CANARY"), "input: {input:?} output: {output}");
        assert_eq!(output, expected, "input: {input:?}");
    }
}

// Java left part of each of these values visible: `SECRET`, `RET`, and the whole value.
#[test]
fn values_between_escaped_quotes_or_behind_an_escaped_percent_are_masked_whole() {
    assert_cases(&[
        (r#"password=\"SECRET RET\""#, r#"password=\"<redacted>\""#),
        (r#"-pw \"SEC RET\""#, "-pw <redacted>"),
        (r"password\u0025\u0033dSECRET", "password%3d<redacted>"),
        (
            r#"\\wsl.localhost\Ubuntu\katago gtp -override-config password=\"SECRET RET\" -model m.bin"#,
            r#"\\wsl.localhost\Ubuntu\katago gtp -override-config password=\"<redacted>\" -model m.bin"#,
        ),
        (
            r#"plink -pw \"SEC RET\" user@host \\wsl.localhost\Ubuntu\katago gtp"#,
            r"plink -pw <redacted> user@host \\wsl.localhost\Ubuntu\katago gtp",
        ),
        (r#"plink -pw CANARY\"SEC RET\" user@host"#, "plink -pw <redacted> user@host"),
        (r"token: \'SEC RET\' next", r"token: \'<redacted>\' next"),
        (r#"password=\"SEC\\\"RET TAIL\" next"#, r#"password=\"<redacted>\" next"#),
        (r#"password=\"SEC RET"#, r#"password=\"<redacted>\""#),
        (r"note=\u0025 kept", r"note=\u0025 kept"),
        // A comma inside the escaped quotes belongs to the value; the next setting stays.
        (r#"-override-config password=\"SEC,RET\",maxVisits=5"#, r#"-override-config password=\"<redacted>\",maxVisits=5"#),
        (r"-override-config password=\'SEC,RET\',maxVisits=5", r"-override-config password=\'<redacted>\',maxVisits=5"),
        // A percent-encoded assignment before escaped quotes.
        (r#"body=password%3D\"SEC RET\"&stage=done"#, r#"body=password%3D\"<redacted>\"&stage=done"#),
        (r"body=token%3D\'SEC RET\' stage=done", r"body=token%3D\'<redacted>\' stage=done"),
        (r#"password\u0025\u0033d\"SEC RET\" stage=done"#, r#"password%3d"<redacted>" stage=done"#),
        // An escaped backslash ending the value (`\\\\\"` decodes to `\\"`) closes it: the rest stays.
        (r#"plink -pw \"SEC\\\\\" -P 22 user@host"#, "plink -pw <redacted> -P 22 user@host"),
        (r#"password=\"SEC\\\\\" -P 22 user@host"#, r#"password=\"<redacted>\" -P 22 user@host"#),
        // The masked value ends at its closing quote: a later comma is not part of it.
        (
            r#"password=\"SEC,RET\" -model m.bin -override-config maxVisits=5,numSearchThreads=2"#,
            r#"password=\"<redacted>\" -model m.bin -override-config maxVisits=5,numSearchThreads=2"#,
        ),
        (
            r#"password= \"SEC,RET\" -model \\wsl.localhost\Ubuntu\m.bin -override-config maxVisits=5,numSearchThreads=2"#,
            r#"password= \"<redacted>\" -model \\wsl.localhost\Ubuntu\m.bin -override-config maxVisits=5,numSearchThreads=2"#,
        ),
        // Inside a quoted assignment, escaped quotes that close bound the value; ones that never
        // close end at the outer quote.
        (r#""password=\"SEC,RET\",maxVisits=5""#, r#""password=\"<redacted>\",maxVisits=5""#),
        (r#"'password=\"SEC' -model m.bin"#, "'password=<redacted>' -model m.bin"),
        (r#"'password=\"SEC,RET' -model m.bin"#, "'password=<redacted>' -model m.bin"),
        (r#"'password= \"SEC,RET\"' -model m.bin"#, "'password= <redacted>' -model m.bin"),
        (r#"'password=\"SEC' -model \"m.bin\""#, r#"'password=<redacted>' -model \"m.bin\""#),
        // An empty value hides nothing and ends at its quote.
        (r#"-override-config "password=" -model m.bin"#, r#"-override-config "password=<redacted>" -model m.bin"#),
        ("-override-config 'password=',maxVisits=5", "-override-config 'password=<redacted>',maxVisits=5"),
    ]);
}

// Launch arguments join an unquoted prefix and the quoted text right after it into one value
// (`password=PRE"two words"` is the single argument `password=PREtwo words`), as `-pw` already
// reads it. Java masked only `PRE`.
#[test]
fn an_unquoted_prefix_and_the_quoted_text_joined_to_it_are_masked_as_one_value() {
    assert_cases(&[
        (r#"password=PRE"SEC RET" next"#, "password=<redacted> next"),
        (r#"password=PRE\"SEC RET\" next"#, "password=<redacted> next"),
        ("token: PRE'SEC RET' next", "token: <redacted> next"),
        (r#"password=PRE"SEC RET"MID\"MORE TAIL\" next"#, "password=<redacted> next"),
        (r#"password=PRE\"SEC\\\"RET TAIL\" next"#, "password=<redacted> next"),
        (r#"password=PRE"SEC RET"#, "password=<redacted>"),
        // Quoted text joined to the value may start with a space or hold a comma.
        (r#"password=PRE" CANARY" next"#, "password=<redacted> next"),
        ("password=PRE' CANARY' next", "password=<redacted> next"),
        (r#"password=PRE\" CANARY\" next"#, "password=<redacted> next"),
        (r"password=PRE\' CANARY\' next", "password=<redacted> next"),
        (r#"password=PRE"CANARY, TAIL" next"#, "password=<redacted> next"),
        ("password=PRE'CANARY, TAIL' next", "password=<redacted> next"),
        (r#"password=PRE\"CANARY, TAIL\" next"#, "password=<redacted> next"),
        (r"password=PRE\'CANARY, TAIL\' next", "password=<redacted> next"),
        (
            r#"{"command":"katago password=PRE\" CANARY\" next","name":"A"}"#,
            r#"{"command":"katago password=<redacted> next","name":"A"}"#,
        ),
        // The value still ends at the next setting or argument.
        (r#"-override-config password=PRE"SEC,RET",maxVisits=5"#, "-override-config password=<redacted>,maxVisits=5"),
        (
            r#"password=PRE\"SEC RET\" -model \\wsl.localhost\Ubuntu\m.bin"#,
            r"password=<redacted> -model \\wsl.localhost\Ubuntu\m.bin",
        ),
        // A later argument holding a comma is not part of the masked value.
        (
            r#"katago -override-config password=PRE"CANARY" -model a,b.bin"#,
            "katago -override-config password=<redacted> -model a,b.bin",
        ),
        (
            r#"katago -override-config "maxVisits=5, password=PRE"CANARY" -model a,b.bin""#,
            r#"katago -override-config "maxVisits=5, password=<redacted> -model a,b.bin""#,
        ),
        // A quote that closes the text around the assignment is not joined to the value.
        (
            r#"-override-config "maxVisits=5,password=SEC" -model m.bin"#,
            r#"-override-config "maxVisits=5,password=<redacted>" -model m.bin"#,
        ),
        (
            r#"-override-config "maxVisits=5,password=SEC","rules=chinese""#,
            r#"-override-config "maxVisits=5,password=<redacted>","rules=chinese""#,
        ),
        (
            r#"{"command":"katago password=SEC","name":"A"}"#,
            r#"{"command":"katago password=<redacted>","name":"A"}"#,
        ),
        // A quote inside quoted text opened earlier does not start a joined part either.
        (
            r#"it's "password=SEC" -model m.bin"#,
            r#"it's "password=<redacted>" -model m.bin"#,
        ),
    ]);
}

// Masked output is never mistaken for a value that is already masked: raw text reading
// `<redacted>`, or the sanitizer's internal marker, is masked like any other value.
#[test]
fn a_value_that_reads_like_the_mask_is_masked_whole() {
    assert_cases(&[
        (
            r#"katago -override-config "maxVisits=5,password=<redacted> CANARY,numSearchThreads=2""#,
            r#"katago -override-config "maxVisits=5,password=<redacted>,numSearchThreads=2""#,
        ),
        (
            "katago -override-config password=<redacted> CANARY,maxSimultaneousGames=1",
            "katago -override-config password=<redacted>,maxSimultaneousGames=1",
        ),
        (r#"password=<redacted>"x CANARY" next"#, "password=<redacted> next"),
        (
            "katago -override-config password=\u{FDD0} CANARY,maxSimultaneousGames=1",
            "katago -override-config password=<redacted>,maxSimultaneousGames=1",
        ),
        // The internal marker, a Unicode noncharacter, is not kept in other text either.
        ("note=\u{FDD0} kept", "note=\u{FFFD} kept"),
    ]);
}

#[test]
fn a_percent_encoded_assignment_joined_to_quoted_text_is_masked_whole() {
    assert_cases(&[
        (r#"password%3Dabc"x y""#, "password%3D<redacted>"),
        (r#"body=password%3Dabc"x CANARY" next"#, "body=password%3D<redacted> next"),
        ("body=password%3Dabc'x CANARY'&stage=done", "body=password%3D<redacted>&stage=done"),
        (r#"body=password%3Dabc\"x CANARY\" next"#, "body=password%3D<redacted> next"),
        (r"body=password%3Dabc\'x CANARY\' next", "body=password%3D<redacted> next"),
        (r#"body=%70assword=abc"x CANARY" next"#, "body=%70assword=<redacted> next"),
        (r#"body=token%253Dabc"x CANARY"&stage=done"#, "body=token%253D<redacted>&stage=done"),
        (r#"password\u0025\u0033dabc"x CANARY" next"#, "password%3d<redacted> next"),
        // A quote that closes the text around the assignment is not joined to the value.
        (r#""body=password%3Dabc" next"#, r#""body=password%3D<redacted>" next"#),
    ]);
}

#[test]
fn a_setting_between_escaped_quotes_ends_at_the_closing_escaped_quote() {
    assert_cases(&[
        (
            r#"-override-config \"maxVisits=5,password=SEC\" -model m.bin"#,
            r#"-override-config \"maxVisits=5,password=<redacted>\" -model m.bin"#,
        ),
        (
            r#"-override-config \"maxVisits=5,password=SEC RET\" -model m.bin"#,
            r#"-override-config \"maxVisits=5,password=<redacted>\" -model m.bin"#,
        ),
        (
            r#"-override-config \"maxVisits=5,password=SEC\",\"rules=chinese\""#,
            r#"-override-config \"maxVisits=5,password=<redacted>\",\"rules=chinese\""#,
        ),
        (
            r#"-override-config \"password=SEC\" -model m.bin"#,
            r#"-override-config \"password=<redacted>\" -model m.bin"#,
        ),
        (
            r#"{"command":"katago -override-config \"a=1,password=SEC\" -model m","name":"A"}"#,
            r#"{"command":"katago -override-config \"a=1,password=<redacted>\" -model m","name":"A"}"#,
        ),
    ]);
}

// A launch option after an unquoted space starts the next argument, so a setting's value stops
// before it unless the value reaches the next setting or the end of the text.
#[test]
fn a_setting_value_ends_before_a_following_launch_option() {
    assert_cases(&[
        (
            "katago -override-config password=abc -model a,b.bin",
            "katago -override-config password=<redacted> -model a,b.bin",
        ),
        (
            "katago -override-config maxVisits=5,password=abc -model a,b.bin",
            "katago -override-config maxVisits=5,password=<redacted> -model a,b.bin",
        ),
        (
            "katago -override-config maxVisits=5,password=abc -model \"m b.bin\"",
            "katago -override-config maxVisits=5,password=<redacted> -model \"m b.bin\"",
        ),
        // Inside one quoted argument a value may hold spaces.
        (
            r#"katago -override-config "maxVisits=5,password=abc CANARY,numSearchThreads=2""#,
            r#"katago -override-config "maxVisits=5,password=<redacted>,numSearchThreads=2""#,
        ),
        (
            r#"katago -override-config "maxVisits=5,password=abc CANARY,tail""#,
            r#"katago -override-config "maxVisits=5,password=<redacted>,tail""#,
        ),
        (
            "katago -override-config password=abc CANARY,maxSimultaneousGames=1",
            "katago -override-config password=<redacted>,maxSimultaneousGames=1",
        ),
    ]);
}

// Without a launch option after it, a space may belong to the value, which stays masked through
// the comma.
#[test]
fn a_setting_value_with_a_space_and_no_following_option_is_masked_through_the_comma() {
    assert_cases(&[
        ("password=abc def,ghi", "password=<redacted>,ghi"),
        (
            "katago -override-config password=abc CANARY,tail",
            "katago -override-config password=<redacted>,tail",
        ),
    ]);
}

// The launcher splits arguments at ASCII spaces only, so a tab is part of the value, and an option
// ends the value only with its argument on the same line.
#[test]
fn a_setting_value_ends_only_at_an_ascii_space_before_an_option_and_its_argument_on_the_line() {
    assert_cases(&[
        (
            "katago -override-config password=PRE\t-x\tCANARY,tail",
            "katago -override-config password=<redacted>,tail",
        ),
        ("password=PRE -x,tail\nNEXT CANARY", "password=<redacted>,tail\nNEXT CANARY"),
        ("password=pre\t-model\tCANARY -model a,b.bin", "password=<redacted> -model a,b.bin"),
        ("password=a\t-x b,c", "password=<redacted>,c"),
        ("maxVisits=5,password=a --xy b,c.bin", "maxVisits=5,password=<redacted> --xy b,c.bin"),
        ("maxVisits=5,password=a -x b,c.bin", "maxVisits=5,password=<redacted> -x b,c.bin"),
    ]);
}

// A value an earlier pass masked may have held a quote, so a later space does not end the setting.
#[test]
fn a_setting_value_holding_masked_text_is_not_ended_at_a_space() {
    assert_cases(&[(
        r#"%3Dpassword%3D\"maxVisits=5,password="\"maxVisits=5,password=a password%3Db --xy 'CANARY"#,
        r#"%3Dpassword%3D"<redacted>"maxVisits=5,password=<redacted>"#,
    )]);
}

// An assignment at the end of a value takes the quoted text joined to it, and the value goes on
// after it the way it would without the assignment.
#[test]
fn a_setting_value_goes_on_after_a_quoted_assignment_value() {
    assert_cases(&[
        ("maxVisits=5,password=token: \":\"Bearer CANARY", "maxVisits=5,password=<redacted>"),
        ("maxVisits=5,password=a ?key=\"x\" CANARY", "maxVisits=5,password=<redacted>"),
        ("maxVisits=5,password=x token: \"a b\" CANARY", "maxVisits=5,password=<redacted>"),
    ]);
}

// A query credential at the end of a value keeps the query rule's reach past the comma.
#[test]
fn a_query_credential_ending_a_setting_value_is_masked_past_the_comma() {
    assert_cases(&[
        (
            r#"\"maxVisits=5,password=a -5 ?api_key=b,CANARY"#,
            r#"\"maxVisits=5,password=<redacted> ?api_key=<redacted>"#,
        ),
        ("maxVisits=5,password=a ?api_key=b,CANARY", "maxVisits=5,password=<redacted> ?api_key=<redacted>"),
        (
            "maxVisits=5,password=a b ?api_key=c,CANARY next",
            "maxVisits=5,password=<redacted> ?api_key=<redacted> next",
        ),
    ]);
}

// An escaped quote that does not close the quoting around the list belongs to the value.
#[test]
fn an_escaped_quote_inside_a_single_quoted_list_stays_in_the_setting_value() {
    assert_cases(&[
        (
            r#"-override-config 'maxVisits=5,password=PRE WORD\" CANARY,rules=chinese'"#,
            "-override-config 'maxVisits=5,password=<redacted>,rules=chinese'",
        ),
        (
            r#"-override-config 'maxVisits=5,password=one two\" CANARY,rules=chinese'"#,
            "-override-config 'maxVisits=5,password=<redacted>,rules=chinese'",
        ),
        (
            r#"-override-config \"maxVisits=5,password=SEC\" -model m.bin"#,
            r#"-override-config \"maxVisits=5,password=<redacted>\" -model m.bin"#,
        ),
    ]);
}

#[test]
fn an_escaped_assignment_closed_before_the_enclosing_json_quote_keeps_the_json() {
    assert_cases(&[
        (
            r#"{"command":"katago -override-config \"password=SEC\"","name":"A"}"#,
            r#"{"command":"katago -override-config \"password=<redacted>\"","name":"A"}"#,
        ),
        (
            r#"{"command":"katago -override-config \"a=1,password=SEC\" -model m","name":"A"}"#,
            r#"{"command":"katago -override-config \"a=1,password=<redacted>\" -model m","name":"A"}"#,
        ),
    ]);
}

#[test]
fn an_encoded_query_value_joined_to_quoted_text_is_masked_whole() {
    assert_cases(&[
        (r#"?key=password%3Dpre"two CANARY"&stage=done"#, "?key=<redacted>&stage=done"),
        (r#"body=password%3Dpre"two CANARY" next"#, "body=password%3D<redacted> next"),
    ]);
}

// Scanning a run of spaces is linear in its length: four times the run takes far less than
// sixteen times as long.
#[test]
fn a_long_run_of_spaces_in_a_setting_value_is_scanned_in_linear_time() {
    fn fastest(spaces: usize) -> std::time::Duration {
        let input = format!("password=a{}b,c.bin", " ".repeat(spaces));
        (0..3)
            .map(|_| {
                let started = std::time::Instant::now();
                assert_eq!(sanitize(&input), "password=<redacted>,c.bin");
                started.elapsed()
            })
            .min()
            .expect("three runs")
    }
    let short = fastest(8_000);
    let long = fastest(32_000);
    assert!(long < short * 8, "8000 spaces: {short:?}, 32000 spaces: {long:?}");
}
