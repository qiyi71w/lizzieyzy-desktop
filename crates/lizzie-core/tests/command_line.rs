//! The files a command line names (引擎列表 更换…, the setup confirmation's engine choice): read
//! and replaced through `engine::command_line`, everything else of the line kept byte for byte.
//! The engine list's reading of an entry also says whether it runs on another host.

use lizzie_core::engine::cloud::{CloudLaunch, CloudProvider};
use lizzie_core::engine::command_line::{
    local_katago_files, named_file, read_command, replace_file, CommandFile, CommandReading, KataGoFiles, NamedFile,
    ReplaceError,
};
use lizzie_core::engine::gtp::split_command;
use lizzie_core::engine::profile::EngineProfile;
use lizzie_core::engine::ssh::SshSettings;

fn named(option: &str, path: &str) -> Option<NamedFile> {
    Some(NamedFile {
        option: option.into(),
        path: path.into(),
    })
}

/// `replace_file`, checked to change no token but the one replaced.
fn replaced(command: &str, file: CommandFile, path: &str) -> String {
    let out = replace_file(command, file, path).unwrap();
    let (before, after) = (split_command(command.trim()), split_command(out.trim()));
    assert_eq!(before.len(), after.len(), "{out}");
    assert_eq!(before.iter().zip(&after).filter(|(a, b)| a != b).count(), 1, "{out}");
    out
}

const SPACED: &str = r#""C:\Program Files\KataGo\katago.exe" gtp -model "D:\My Weights\b18 c384.bin.gz" -config "D:\KataGo configs\gtp.cfg" -override-config numSearchThreads=8"#;

#[test]
fn spaced_quoted_paths_are_read_without_their_quotes() {
    assert_eq!(
        named_file(SPACED, CommandFile::Model),
        named("-model", r"D:\My Weights\b18 c384.bin.gz")
    );
    assert_eq!(
        named_file(SPACED, CommandFile::Config),
        named("-config", r"D:\KataGo configs\gtp.cfg")
    );
    assert_eq!(
        named_file(SPACED, CommandFile::Program),
        named("", r"C:\Program Files\KataGo\katago.exe")
    );
}

#[test]
fn replacing_the_weights_changes_only_the_model_value() {
    let out = replaced(SPACED, CommandFile::Model, r"E:\new weights\b28.bin.gz");
    assert_eq!(
        out,
        r#""C:\Program Files\KataGo\katago.exe" gtp -model "E:\new weights\b28.bin.gz" -config "D:\KataGo configs\gtp.cfg" -override-config numSearchThreads=8"#
    );
    assert_eq!(
        named_file(&out, CommandFile::Model),
        named("-model", r"E:\new weights\b28.bin.gz")
    );
    // A path without spaces or quotes needs none.
    assert_eq!(
        replaced(SPACED, CommandFile::Config, "/cfg/analysis.cfg"),
        r#""C:\Program Files\KataGo\katago.exe" gtp -model "D:\My Weights\b18 c384.bin.gz" -config /cfg/analysis.cfg -override-config numSearchThreads=8"#
    );
}

#[test]
fn the_rest_of_the_line_keeps_its_spacing_quotes_and_surrounding_whitespace() {
    let command = "  katago  gtp   -model 'a b.bin.gz'   -config c.cfg\n";
    assert_eq!(
        replaced(command, CommandFile::Model, "/w/x.bin.gz"),
        "  katago  gtp   -model /w/x.bin.gz   -config c.cfg\n"
    );
    assert_eq!(
        replaced(command, CommandFile::Config, "/my cfg/d.cfg"),
        "  katago  gtp   -model 'a b.bin.gz'   -config \"/my cfg/d.cfg\"\n"
    );
    assert_eq!(
        replaced(command, CommandFile::Program, "/opt/Kata Go/katago"),
        "  \"/opt/Kata Go/katago\"  gtp   -model 'a b.bin.gz'   -config c.cfg\n"
    );
}

/// 引擎列表's 程序 / 权重 / 配置 lists replace one value after another in the same draft line, the
/// same value again included: each step changes only its own value, every other byte stays.
#[test]
fn replacements_one_after_another_change_only_their_own_values() {
    let steps = [
        (CommandFile::Program, "/opt/Kata Go 2/katago"),
        (CommandFile::Model, "/w/new b28.bin.gz"),
        (CommandFile::Config, "/cfg/gtp.cfg"),
        (CommandFile::Model, "/w/it's b40.bin.gz"),
        (CommandFile::Program, r"C:\Program Files\KataGo\katago.exe"),
        (CommandFile::Config, r"D:\KataGo configs\gtp.cfg"),
        (CommandFile::Model, r"D:\My Weights\b18 c384.bin.gz"),
    ];
    let files = [CommandFile::Program, CommandFile::Model, CommandFile::Config];
    let mut line = SPACED.to_string();
    for (file, path) in steps {
        let before = files.map(|f| named_file(&line, f));
        line = replaced(&line, file, path);
        for (f, was) in files.into_iter().zip(before) {
            let now = named_file(&line, f);
            if f == file {
                assert_eq!(now.unwrap().path, path, "{line}");
            } else {
                assert_eq!(now, was, "{line}");
            }
        }
    }
    // Back to the first values, the line is the one it started from, byte for byte.
    assert_eq!(line, SPACED);
    let line = replaced(&replaced(SPACED, CommandFile::Model, "/w/a.bin.gz"), CommandFile::Model, "/w/b c.bin.gz");
    assert_eq!(line, SPACED.replace(r#""D:\My Weights\b18 c384.bin.gz""#, r#""/w/b c.bin.gz""#));
    // The `=` form keeps its spelling through several replacements.
    let mut line = "katago gtp --weights=/w/a.bin.gz --config=c.cfg".to_string();
    for path in ["/w/b b.bin.gz", "/w/c.bin.gz", "/w/it's.bin.gz"] {
        line = replaced(&line, CommandFile::Model, path);
    }
    assert_eq!(line, r#"katago gtp --weights="/w/it's.bin.gz" --config=c.cfg"#);
}

#[test]
fn quotes_follow_join_command_and_a_path_with_both_kinds_is_refused() {
    let command = "katago gtp -model a.bin.gz -config c.cfg";
    assert_eq!(
        replaced(command, CommandFile::Model, r#"/w/"x".bin.gz"#),
        r#"katago gtp -model '/w/"x".bin.gz' -config c.cfg"#
    );
    assert_eq!(
        replaced(command, CommandFile::Model, "/w/it's.bin.gz"),
        r#"katago gtp -model "/w/it's.bin.gz" -config c.cfg"#
    );
    assert_eq!(
        replace_file(command, CommandFile::Model, r#"/w/it's "x".bin.gz"#),
        Err(ReplaceError::Unrepresentable)
    );
}

#[test]
fn aliases_and_the_equals_form_keep_their_spelling() {
    let command = "katago gtp --weights w.bin.gz --config=/c/gtp.cfg";
    assert_eq!(named_file(command, CommandFile::Model), named("--weights", "w.bin.gz"));
    assert_eq!(
        named_file(command, CommandFile::Config),
        named("--config", "/c/gtp.cfg")
    );
    // The option and its `=` stay as written; only the value after them is replaced.
    assert_eq!(
        replaced(command, CommandFile::Config, "/new dir/x.cfg"),
        r#"katago gtp --weights w.bin.gz --config="/new dir/x.cfg""#
    );
    let command = r#"katago gtp -model="/a b/w.bin.gz" -config c.cfg"#;
    assert_eq!(
        named_file(command, CommandFile::Model),
        named("-model", "/a b/w.bin.gz")
    );
    assert_eq!(
        replaced(command, CommandFile::Model, "/w2.bin.gz"),
        "katago gtp -model=/w2.bin.gz -config c.cfg"
    );
}

#[test]
fn an_equals_outside_quotes_keeps_every_byte_before_it() {
    for (command, file, path, expected) in [
        (
            "katago gtp '-model'=a.gz -config c.cfg",
            CommandFile::Model,
            "/new dir/b.bin.gz",
            r#"katago gtp '-model'="/new dir/b.bin.gz" -config c.cfg"#,
        ),
        (
            r#"katago gtp '--model'="/old dir/a" -config c.cfg"#,
            CommandFile::Model,
            "/w/x.bin.gz",
            "katago gtp '--model'=/w/x.bin.gz -config c.cfg",
        ),
        (
            r#"katago gtp -model w.bin.gz "-"-config=c.cfg"#,
            CommandFile::Config,
            "/my cfg/d.cfg",
            r#"katago gtp -model w.bin.gz "-"-config="/my cfg/d.cfg""#,
        ),
    ] {
        assert_eq!(replaced(command, file, path), expected, "{command}");
        assert_eq!(named_file(expected, file).unwrap().path, path, "{expected}");
    }
    // `=` inside the quotes: the token is rewritten whole, the value read the same way after.
    let command = r#"katago gtp "-model=/a b/w.bin.gz" -config c.cfg"#;
    assert_eq!(named_file(command, CommandFile::Model), named("-model", "/a b/w.bin.gz"));
    assert_eq!(
        replaced(command, CommandFile::Model, "/w2 x.bin.gz"),
        r#"katago gtp "-model=/w2 x.bin.gz" -config c.cfg"#
    );
}

#[test]
fn an_option_followed_by_another_option_has_no_value() {
    use CommandFile::{Config, Model};
    for (command, file) in [
        ("katago gtp -model a.bin.gz --weights", Model),
        ("katago gtp -model -config c.cfg", Model),
        ("katago gtp -config c.cfg --config", Config),
        ("katago gtp -config -model a.bin.gz", Config),
        ("katago gtp --weights --model=a.bin.gz -config c.cfg", Model),
    ] {
        assert_eq!(named_file(command, file), None, "{command}");
        assert_eq!(replace_file(command, file, "/x"), Err(ReplaceError::NotFound), "{command}");
        let files = local_katago_files(&profile(command)).unwrap();
        assert_eq!(if file == Model { files.model } else { files.config }, None, "{command}");
    }
    // The option without a value takes nothing from the next one.
    assert_eq!(named_file("katago gtp -model -config c.cfg", Config), named("-config", "c.cfg"));
    assert_eq!(named_file("katago gtp -config -model a.bin.gz", Model), named("-model", "a.bin.gz"));
}

#[test]
fn a_file_named_not_at_all_or_more_than_once_is_not_found() {
    use CommandFile::{Config, Model, Program};
    for (command, file) in [
        ("katago gtp -config c.cfg", Model),
        ("katago gtp -model a.bin.gz", Config),
        // No value after the option.
        ("katago gtp -config c.cfg -model", Model),
        // Two weights, or two configs (KataGo layers configs): no single file to replace.
        ("katago gtp -model a.bin.gz --weights b.bin.gz -config c.cfg", Model),
        ("katago gtp -model a.bin.gz -config c.cfg -config=d.cfg", Config),
        // Other options that name models.
        ("katago gtp -human-model h.bin.gz -analysis-model a.bin.gz", Model),
        ("", Model),
        ("   ", Program),
    ] {
        assert_eq!(named_file(command, file), None, "{command}");
        assert_eq!(
            replace_file(command, file, "/x"),
            Err(ReplaceError::NotFound),
            "{command}"
        );
    }
    // An empty value is still the one value named.
    assert_eq!(
        named_file(r#"katago gtp -model """#, CommandFile::Model),
        named("-model", "")
    );
}

fn profile(command: &str) -> EngineProfile {
    EngineProfile {
        command: command.into(),
        ..EngineProfile::default()
    }
}

#[test]
fn a_local_katagomo_entry_can_still_edit_its_model() {
    let command = "KataGomo.exe gtp -model old.onnx -config gtp.cfg";
    let entry = profile(command);
    assert!(local_katago_files(&entry).unwrap().model.is_some());
    assert_eq!(replaced(command, CommandFile::Model, "renju.onnx"), "KataGomo.exe gtp -model renju.onnx -config gtp.cfg");
    assert!(lizzie_core::resources::setup_target(&entry).is_none());
}

#[test]
fn only_local_katago_engines_have_katago_files() {
    assert_eq!(
        local_katago_files(&profile(SPACED)),
        Some(KataGoFiles {
            program: named("", r"C:\Program Files\KataGo\katago.exe").unwrap(),
            model: named("-model", r"D:\My Weights\b18 c384.bin.gz"),
            config: named("-config", r"D:\KataGo configs\gtp.cfg"),
        })
    );
    // Each file on its own: a line without -config still has its weights.
    assert_eq!(
        local_katago_files(&profile("/opt/katago/katago gtp -model w.bin.gz")),
        Some(KataGoFiles {
            program: named("", "/opt/katago/katago").unwrap(),
            model: named("-model", "w.bin.gz"),
            config: None
        })
    );
    let remote = EngineProfile {
        ssh: Some(SshSettings {
            host: "10.0.0.2".into(),
            user: "go".into(),
            ..SshSettings::default()
        }),
        ..profile("katago gtp -model w.bin.gz -config c.cfg")
    };
    for p in [
        remote,
        profile("ssh go@10.0.0.2 katago gtp -model w.bin.gz -config c.cfg"),
        profile(r#""D:\leela\leelaz.exe" -g --weights w.gz"#),
        profile("https://example.com/katago gtp -model w.bin.gz"),
    ] {
        assert_eq!(local_katago_files(&p), None, "{}", p.command);
    }
}

/// The engine list tags an entry 远程 (and leaves its threads to the host) exactly when the core
/// runs it on another host: an SSH or 远程算力 entry, or a command that starts ssh / plink by any
/// path; a local KataGo with a URL among its arguments is local and keeps its files.
#[test]
fn the_engine_list_reads_remote_entries_as_the_core_runs_them() {
    let ssh = EngineProfile {
        ssh: Some(SshSettings {
            host: "10.0.0.2".into(),
            user: "go".into(),
            ..SshSettings::default()
        }),
        ..profile("katago gtp -model w.bin.gz -config c.cfg")
    };
    let cloud = EngineProfile {
        cloud: Some(CloudLaunch {
            provider: CloudProvider::Custom,
            identifier: String::new(),
            args: String::new(),
            url: "wss://example.com/engine".into(),
        }),
        ..profile("custom")
    };
    for p in [
        ssh,
        cloud,
        profile("plink.exe -batch go@10.0.0.2 katago gtp"),
        profile(r#""C:\Program Files\PuTTY\plink.exe" -batch go@10.0.0.2 katago gtp"#),
        profile("/usr/bin/ssh go@10.0.0.2 katago gtp -model w.bin.gz"),
        profile("ssh go@10.0.0.2 katago gtp"),
    ] {
        let read = read_command(&p);
        assert!(read.remote && read.files.is_none(), "{} {read:?}", p.command);
    }
    let url = r#"/opt/katago/katago gtp -model w.bin.gz -override-config "url=https://example.com/x""#;
    let read = read_command(&profile(url));
    assert!(!read.remote && read.benchmark, "{read:?}");
    assert_eq!(read.files, local_katago_files(&profile(url)));
    assert_eq!(read.files.unwrap().model, named("-model", "w.bin.gz"));
    let local = CommandReading { remote: false, benchmark: false, files: None };
    for command in ["python3 engine.py --url http://example.com", "leelaz -g --weights w.gz", ""] {
        assert_eq!(read_command(&profile(command)), local, "{command}");
    }
}
