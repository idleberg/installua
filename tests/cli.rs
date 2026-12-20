//! What the commands promise, checked by running them.
//!
//! Everything else in this suite calls the library, which is the right level
//! for a question about the language. These are questions about the *shell*:
//! which pass a command runs and what it exits with are decisions made in
//! `src/main.rs` and visible nowhere else, and `installua check` exiting 0 on a
//! program `installua build` rejects is exactly the kind of thing a library
//! test cannot see.

use std::path::{Path, PathBuf};
use std::process::Command;

/// A program with one error, raised by the **lowering** and by nothing before
/// it: `manifest.gdiScaling` is a real setting written under a name that is not
/// one, so the frontend parses it and the resolver has nothing to say about it.
const LOWERING_ERROR: &str = "\
attributes { name = \"A\", outFile = \"a.exe\", manifestGdiScaling = true }
installer { page.instFiles {}, section(\"Core\", function() detailPrint(\"x\") end) }
";

/// The same program written right.
const CLEAN: &str = "\
attributes { name = \"A\", outFile = \"a.exe\", manifest = { gdiScaling = true } }
installer { page.instFiles {}, section(\"Core\", function() detailPrint(\"x\") end) }
";

/// `installua <args>`, against a source written to its own file.
///
/// The file goes beside the fixtures for the reason the tier-3 scripts do: a
/// path in a program is resolved against the file that names it, so a program
/// under test has to live somewhere a relative path would work from.
fn run(name: &str, source: &str, command: &str) -> (bool, String) {
    run_with(name, source, command, &[])
}

/// The same, plus whatever flags the case is about — `-D` so far.
fn run_with(name: &str, source: &str, command: &str, flags: &[&str]) -> (bool, String) {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures");
    let script = fixtures.join(name);
    std::fs::write(&script, source).expect("write the program");

    let output = Command::new(PathBuf::from(env!("CARGO_BIN_EXE_installua")))
        .arg(command)
        .arg(&script)
        .args(flags)
        .current_dir(&fixtures)
        .output()
        .expect("run installua");

    let _ = std::fs::remove_file(&script);
    // `emit` writes beside its input, so its output is named after the file
    // this just wrote. `check` writes nothing, which is what
    // [`check_writes_no_nsi`] is for.
    let _ = std::fs::remove_file(script.with_extension("nsi"));

    // Both streams, because which one a diagnostic goes to is not what this
    // asks about.
    (
        output.status.success(),
        format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ),
    )
}

/// The whole of the bug: `check` ran the frontend and the resolver and stopped,
/// so every unknown field, every retired instruction and every page and control
/// error passed it — while `build` rejected the same file. A check that exits 0
/// on a program that does not compile is worse than no check, because it is the
/// one a CI job is wired to.
#[test]
fn check_fails_on_an_error_only_the_lowering_finds() {
    let (passed, output) = run("check-lowering.lua", LOWERING_ERROR, "check");
    assert!(!passed, "`check` accepted a program that does not compile");
    assert!(
        output.contains("unknown-field"),
        "`check` failed without saying why:\n{output}"
    );
}

/// And it is the same answer `build` gives, which is what "everything `build`
/// would say" claims. Asserted against the two runs rather than against a
/// remembered string: the promise is that they agree, not that either says
/// something in particular.
#[test]
fn check_says_what_emit_says() {
    let (_, checked) = run("check-agrees.lua", LOWERING_ERROR, "check");
    let (_, emitted) = run("emit-agrees.lua", LOWERING_ERROR, "emit");

    let strip = |text: String, name: &str| text.replace(name, "<program>");
    assert_eq!(
        strip(checked, "check-agrees.lua"),
        strip(emitted, "emit-agrees.lua")
    );
}

/// The other half, and it is not a formality: a `check` that always failed
/// would pass the test above.
#[test]
fn check_passes_a_program_that_compiles() {
    let (passed, output) = run("check-clean.lua", CLEAN, "check");
    assert!(
        passed,
        "`check` rejected a program that compiles:\n{output}"
    );
    assert!(output.is_empty(), "`check` said something:\n{output}");
}

/// `emit` beside a hand-written `.nsi` — a port's original — refuses and keeps
/// it, but writes over its own output the next time round. `output()` gives the
/// child no terminal, which is the refusing half of the guard.
#[test]
fn emit_keeps_a_hand_written_nsi() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures");
    let script = fixtures.join("emit-guard.lua");
    let written = fixtures.join("emit-guard.nsi");
    std::fs::write(&script, CLEAN).expect("write the program");
    std::fs::write(&written, "Name \"by hand\"\n").expect("write the original");

    let emit = || {
        Command::new(PathBuf::from(env!("CARGO_BIN_EXE_installua")))
            .arg("emit")
            .arg(&script)
            .current_dir(&fixtures)
            .output()
            .expect("run installua")
            .status
            .success()
    };
    let refused = !emit();
    let kept = std::fs::read_to_string(&written).unwrap_or_default();
    std::fs::remove_file(&written).expect("remove the original");
    let first = emit();
    let second = emit();
    let _ = std::fs::remove_file(&script);
    let _ = std::fs::remove_file(&written);

    assert!(refused, "`emit` wrote over a hand-written script");
    assert_eq!(kept, "Name \"by hand\"\n");
    assert!(first && second, "`emit` refused its own output");
}

/// `--force` is the way past that refusal without a terminal, and without `-o`
/// naming the same file twice.
#[test]
fn emit_force_writes_over_a_hand_written_nsi() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures");
    let script = fixtures.join("emit-force.lua");
    let written = fixtures.join("emit-force.nsi");
    std::fs::write(&script, CLEAN).expect("write the program");
    std::fs::write(&written, "Name \"by hand\"\n").expect("write the original");

    let forced = Command::new(PathBuf::from(env!("CARGO_BIN_EXE_installua")))
        .arg("emit")
        .arg("--force")
        .arg(&script)
        .current_dir(&fixtures)
        .output()
        .expect("run installua")
        .status
        .success();
    let now = std::fs::read_to_string(&written).unwrap_or_default();
    let _ = std::fs::remove_file(&script);
    let _ = std::fs::remove_file(&written);

    assert!(forced, "`emit --force` refused a hand-written script");
    assert!(
        now.starts_with("; Generated by installua."),
        "`emit --force` left the original:\n{now}"
    );
}

/// And it writes nothing, which is the difference between it and `emit`.
#[test]
fn check_writes_no_nsi() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures");
    let script = fixtures.join("check-writes.lua");
    std::fs::write(&script, CLEAN).expect("write the program");

    let output = Command::new(PathBuf::from(env!("CARGO_BIN_EXE_installua")))
        .arg("check")
        .arg(&script)
        .current_dir(&fixtures)
        .output()
        .expect("run installua");

    let written = fixtures.join("check-writes.nsi");
    let there = written.exists();
    let _ = std::fs::remove_file(&script);
    let _ = std::fs::remove_file(&written);

    assert!(output.status.success(), "`check` failed on a clean program");
    assert!(!there, "`check` wrote `check-writes.nsi`");
}

/// `-D`: the other half of a build parameter, and the half that only exists
/// here. The library takes a map; turning `NAME=VALUE` into one is `main.rs`'s
/// whole contribution to the feature, so this is where it can be wrong.
mod define {
    use super::*;

    const PARAMETERISED: &str = "\
local VERSION <const> = param(\"VERSION\", \"1.4.2\")
attributes { name = \"A\", outFile = \"a.exe\" }
installer { page.instFiles {}, section(\"Core\", function() detailPrint(VERSION) end) }
";

    #[test]
    fn a_define_reaches_the_compile() {
        let (passed, output) = run_with(
            "define-emit.lua",
            PARAMETERISED,
            "emit",
            &["--stdout", "-D", "VERSION=2.0.0"],
        );
        assert!(passed, "{output}");
        assert!(output.contains("!define VERSION \"2.0.0\""), "{output}");
    }

    /// `check` takes it too. It is the gate for the build CI is about to run,
    /// and a program whose parameters are overridden is a different program:
    /// checking it without the `-D`s would be checking something else.
    #[test]
    fn check_takes_the_same_defines() {
        let (passed, output) = run_with(
            "define-check.lua",
            PARAMETERISED,
            "check",
            &["-D", "VERSION=2.0.0"],
        );
        assert!(passed, "{output}");
    }

    /// `--param` is the same flag spelled out, on both the subcommand that
    /// flattens `BuildArgs` and the one that declares its own. Two `#[arg]`
    /// sites means two chances for the long name to be on one and not the
    /// other, so both are covered.
    #[test]
    fn the_long_name_is_the_same_flag() {
        let (passed, output) = run_with(
            "param-long-emit.lua",
            PARAMETERISED,
            "emit",
            &["--stdout", "--param", "VERSION=2.0.0"],
        );
        assert!(passed, "{output}");
        assert!(output.contains("!define VERSION \"2.0.0\""), "{output}");

        let (passed, output) = run_with(
            "param-long-check.lua",
            PARAMETERISED,
            "check",
            &["--param", "VERSION=2.0.0"],
        );
        assert!(passed, "{output}");
    }

    /// A name nothing declares stops the build rather than being ignored —
    /// which is the entire reason parameters are declared in the source.
    #[test]
    fn an_unknown_define_fails_the_command() {
        let (passed, output) = run_with(
            "define-unknown.lua",
            PARAMETERISED,
            "check",
            &["-D", "VERSOIN=2.0.0"],
        );
        assert!(!passed, "an unknown `-D` was accepted:\n{output}");
        assert!(output.contains("unknown-param"), "{output}");
    }

    /// And a `-D` with no value is an *invocation* error, not a diagnostic: the
    /// shape of the flag is this file's business, and there is no program to
    /// blame for it.
    #[test]
    fn a_define_without_a_value_is_refused() {
        let (passed, output) = run_with(
            "define-shapeless.lua",
            PARAMETERISED,
            "check",
            &["-D", "VERSION"],
        );
        assert!(!passed, "a valueless `-D` was accepted:\n{output}");
        assert!(output.contains("has no value"), "{output}");
    }
}

/// The workspace, from the outside: a plugin declared once at the top of a
/// checkout is one an installer under it may call, and the projects
/// `installua.toml` lists are what a command runs on when it is named no file.
///
/// A library test can build the `Declarations` directly — `tests/project.rs`
/// does — but not answer the question this asks, which is whether the *command*
/// walks up before it compiles. That is `Options::for_project`'s doing and the
/// CLI is the only caller of it.
mod monorepo {
    use super::*;

    /// A plugin nothing ships declared, so the compile can only accept the
    /// call below because the workspace's file was read.
    const DECLARED: &str = "\
[[plugin]]
name = \"acme\"
method = \"install\"
nsis = \"acme::Install\"
params = [\"path\"]
outputs = []
";

    const CALLER: &str = "\
attributes { name = \"A\", outFile = \"a.exe\" }
local acme = plugin \"acme\"
installer { page.instFiles {}, section(\"Core\", function() acme.install(\"$INSTDIR\") end) }
";

    /// A checkout with `installua.toml` at the top and one installer two
    /// directories down. `shared` says whether the workspace declares the
    /// plugin at all — the control, since a test whose compile passes either
    /// way proves nothing.
    fn checkout(name: &str, shared: bool) -> PathBuf {
        let root = std::env::temp_dir().join(format!("installua-monorepo-{name}"));
        let _ = std::fs::remove_dir_all(&root);

        let project = root.join("installers/pro");
        std::fs::create_dir_all(&project).expect("create the project");
        std::fs::write(root.join("installua.toml"), "").expect("write the workspace");
        std::fs::write(project.join("install.lua"), CALLER).expect("write the program");
        if shared {
            let dir = root.join(".installua/declarations");
            std::fs::create_dir_all(&dir).expect("create the declarations directory");
            std::fs::write(dir.join("acme.toml"), DECLARED).expect("write the declaration");
        }
        root
    }

    fn check(root: &Path) -> (bool, String) {
        let output = Command::new(PathBuf::from(env!("CARGO_BIN_EXE_installua")))
            .arg("check")
            .arg(root.join("installers/pro/install.lua"))
            .output()
            .expect("run installua");
        (
            output.status.success(),
            format!(
                "{}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            ),
        )
    }

    /// The feature, in one assertion.
    #[test]
    fn a_workspace_declaration_is_read_from_a_project_under_it() {
        let root = checkout("shared", true);
        let (passed, output) = check(&root);
        assert!(
            passed,
            "the workspace's declaration did not reach the project:\n{output}"
        );
    }

    /// And the same checkout without the shared file is rejected, which is what
    /// says the file above did the work.
    #[test]
    fn without_it_the_same_program_is_rejected() {
        let root = checkout("bare", false);
        let (passed, output) = check(&root);
        assert!(!passed, "an undeclared plugin call compiled:\n{output}");
    }

    /// A workspace declaration's `dir` is written against the workspace, and
    /// the output names it from the program — the same line whichever folder
    /// the build ran from. It used to be joined onto the program's folder, as
    /// typed on the command line, so it was right only from that folder.
    #[test]
    fn a_workspace_plugin_dir_is_the_same_from_anywhere() {
        let root = std::env::temp_dir().join("installua-monorepo-dir");
        let _ = std::fs::remove_dir_all(&root);
        let project = root.join("installers/pro");
        let declarations = root.join(".installua/declarations");
        let plugins = root.join("plugins/x86-unicode");
        for dir in [&project, &declarations, &plugins] {
            std::fs::create_dir_all(dir).expect("create the checkout");
        }
        std::fs::write(root.join("installua.toml"), "").expect("write the workspace");
        std::fs::write(
            declarations.join("vendored.toml"),
            "[[plugin]]\nname = \"Vendored\"\nmethod = \"exec\"\n\
             nsis = \"Vendored::Exec\"\nparams = [\"string\"]\noutputs = []\n\
             dir = \"plugins/x86-unicode\"\n",
        )
        .expect("write the declaration");
        std::fs::write(
            project.join("install.lua"),
            "attributes { name = \"A\", outFile = \"a.exe\" }\n\
             local vendored = plugin \"Vendored\"\n\
             installer { page.instFiles {}, section(\"Core\", function() vendored.exec(\"x\") end) }\n",
        )
        .expect("write the program");

        let line = |dir: &Path, file: &str| {
            let (passed, output) = run_in(dir, &["emit", "--stdout", file]);
            assert!(passed, "{output}");
            output
                .lines()
                .find(|line| line.starts_with("!addplugindir"))
                .unwrap_or_else(|| panic!("no `!addplugindir`:\n{output}"))
                .to_string()
        };
        let expected = "!addplugindir \"../../plugins/x86-unicode\"";
        assert_eq!(line(&root, "installers/pro/install.lua"), expected);
        assert_eq!(line(&project, "install.lua"), expected);

        // Tier 3: `makensis` finds the DLL along that line. Any real plugin
        // will do under another name, since the name is all it looks up.
        let Some(nsis) = Command::new("makensis")
            .arg("-HDRINFO")
            .output()
            .ok()
            .and_then(|output| {
                String::from_utf8_lossy(&output.stdout)
                    .split(',')
                    .find_map(|entry| entry.trim().strip_prefix("NSISDIR=").map(PathBuf::from))
            })
        else {
            eprintln!("skipping tier 3: `makensis` is not installed");
            return;
        };
        std::fs::copy(
            nsis.join("Plugins/x86-unicode/nsExec.dll"),
            plugins.join("Vendored.dll"),
        )
        .expect("copy a plugin");
        let (passed, output) = run_in(&root, &["build", "installers/pro/install.lua"]);
        assert!(passed, "{output}");
    }

    /// The same for a header's `dir`, which is `!addincludedir` instead.
    #[test]
    fn a_workspace_header_dir_is_the_same_from_anywhere() {
        let root = std::env::temp_dir().join("installua-monorepo-header-dir");
        let _ = std::fs::remove_dir_all(&root);
        let project = root.join("installers/pro");
        let declarations = root.join(".installua/declarations");
        let include = root.join("include");
        for dir in [&project, &declarations, &include] {
            std::fs::create_dir_all(dir).expect("create the checkout");
        }
        std::fs::write(root.join("installua.toml"), "").expect("write the workspace");
        std::fs::write(
            declarations.join("vendored.toml"),
            "[[header]]\nname = \"Vendored\"\nmethod = \"check\"\n\
             nsis = \"Vendored_Check\"\nparams = [\"string\"]\noutputs = [\"string\"]\n\
             dir = \"include\"\n",
        )
        .expect("write the declaration");
        std::fs::write(include.join("Vendored.nsh"), "!define VENDORED_INCLUDED\n")
            .expect("write the header");
        std::fs::write(
            project.join("install.lua"),
            "attributes { name = \"A\", outFile = \"a.exe\" }\n\
             local vendored = import \"Vendored\"\n\
             installer { page.instFiles {}, section(\"Core\", function() detailPrint(\"x\") end) }\n",
        )
        .expect("write the program");

        let line = |dir: &Path, file: &str| {
            let (passed, output) = run_in(dir, &["emit", "--stdout", file]);
            assert!(passed, "{output}");
            output
                .lines()
                .find(|line| line.starts_with("!addincludedir"))
                .unwrap_or_else(|| panic!("no `!addincludedir`:\n{output}"))
                .to_string()
        };
        let expected = "!addincludedir \"../../include\"";
        assert_eq!(line(&root, "installers/pro/install.lua"), expected);
        assert_eq!(line(&project, "install.lua"), expected);

        // Tier 3: `makensis` finds the header along that line, and nowhere
        // else could — it is neither beside the program nor in `NSISDIR`.
        if Command::new("makensis").arg("-VERSION").output().is_err() {
            eprintln!("skipping tier 3: `makensis` is not installed");
            return;
        }
        let (passed, output) = run_in(&root, &["build", "installers/pro/install.lua"]);
        assert!(passed, "{output}");
    }

    /// `installua <args>`, run from `dir` and named no file.
    pub(super) fn run_in(dir: &Path, args: &[&str]) -> (bool, String) {
        let output = Command::new(PathBuf::from(env!("CARGO_BIN_EXE_installua")))
            .args(args)
            .current_dir(dir)
            .output()
            .expect("run installua");
        (
            output.status.success(),
            format!(
                "{}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            ),
        )
    }

    /// A checkout listing `projects`, each a `name` and a clean program under
    /// `installers/<name>/install.lua`.
    fn listed(name: &str, projects: &[&str]) -> PathBuf {
        let root = std::env::temp_dir().join(format!("installua-workspace-{name}"));
        let _ = std::fs::remove_dir_all(&root);
        let mut file = String::new();
        for project in projects {
            let dir = root.join("installers").join(project);
            std::fs::create_dir_all(&dir).expect("create the project");
            std::fs::write(dir.join("install.lua"), CLEAN).expect("write the program");
            file.push_str(&format!(
                "[[project]]\nname = \"{project}\"\nentry = \"installers/{project}/install.lua\"\n"
            ));
        }
        std::fs::write(root.join("installua.toml"), file).expect("write the workspace");
        root
    }

    /// One project: `emit` with no file compiles it, from the workspace or from
    /// anywhere under it, and writes beside the entry rather than beside the
    /// shell.
    #[test]
    fn one_project_needs_no_file() {
        let root = listed("one", &["pro"]);
        let (passed, output) = run_in(&root.join("installers/pro"), &["emit"]);
        assert!(passed, "{output}");
        assert!(
            root.join("installers/pro/install.nsi").exists(),
            "`emit` wrote nowhere near the entry:\n{output}"
        );
    }

    /// Several: `-p` picks one, and without it the command refuses and names
    /// them rather than building the first.
    #[test]
    fn several_projects_need_p() {
        let root = listed("several", &["pro", "lite"]);

        let (passed, output) = run_in(&root, &["emit"]);
        assert!(!passed, "`emit` picked one of two:\n{output}");
        assert!(output.contains("`pro`, `lite`"), "{output}");

        let (passed, output) = run_in(&root, &["emit", "-p", "lite"]);
        assert!(passed, "{output}");
        assert!(
            root.join("installers/lite/install.nsi").exists(),
            "{output}"
        );
        assert!(
            !root.join("installers/pro/install.nsi").exists(),
            "{output}"
        );
    }

    /// `check` with nothing named checks every project, because it is the CI
    /// gate: one broken installer among several has to fail it.
    #[test]
    fn check_runs_every_project() {
        let root = listed("check", &["pro", "lite"]);
        let (passed, output) = run_in(&root, &["check"]);
        assert!(passed, "{output}");

        std::fs::write(root.join("installers/lite/install.lua"), LOWERING_ERROR)
            .expect("break one program");
        let (passed, output) = run_in(&root, &["check"]);
        assert!(
            !passed,
            "`check` passed a workspace with a broken project:\n{output}"
        );

        let (passed, output) = run_in(&root, &["check", "-p", "pro"]);
        assert!(passed, "{output}");
    }

    /// A file and a project at once is two answers to one question.
    #[test]
    fn a_file_and_a_project_conflict() {
        let root = listed("conflict", &["pro"]);
        let (passed, output) = run_in(&root, &["emit", "installers/pro/install.lua", "-p", "pro"]);
        assert!(!passed, "{output}");
        assert!(output.contains("cannot be used with"), "{output}");
    }

    /// No file and no workspace says which of the two is missing.
    #[test]
    fn no_file_and_no_workspace_is_refused() {
        let root = std::env::temp_dir().join("installua-workspace-none");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join(".git")).expect("create the .git directory");
        let (passed, output) = run_in(&root, &["build"]);
        assert!(!passed, "{output}");
        assert!(output.contains("no `FILE.LUA` given"), "{output}");
    }
}

/// `init`, which is about a *directory* rather than a program — so unlike
/// everything above it works in a scratch one of its own rather than beside the
/// fixtures.
///
/// Only the non-interactive half is covered. `--interactive` is a terminal in
/// raw mode asking questions, and a test that drove it would be testing
/// `clark`; what is testable here is the rule it shares with the bare command,
/// which is what a collision does.
mod init {
    use super::*;

    /// An empty directory, and the binary run in it. Removed and remade each
    /// time, so a run left over from a failed test cannot make the next one
    /// pass.
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("installua-init-{name}"));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create the scratch directory");
        dir
    }

    fn init(dir: &Path, flags: &[&str]) -> (bool, String) {
        let output = Command::new(PathBuf::from(env!("CARGO_BIN_EXE_installua")))
            .arg("init")
            .arg(dir)
            .args(flags)
            .output()
            .expect("run installua");
        (
            output.status.success(),
            format!(
                "{}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            ),
        )
    }

    const CONFIGS: [&str; 2] = [".luarc.json", "selene.toml"];

    #[test]
    fn it_writes_the_config_files() {
        let dir = scratch("writes");
        let (passed, output) = init(&dir, &[]);
        assert!(passed, "{output}");
        for name in CONFIGS {
            assert!(dir.join(name).exists(), "`init` wrote no {name}:\n{output}");
        }
        // The workspace file lists projects only the author can name, so
        // `init` writing one would be a file that says nothing.
        assert!(
            !dir.join("installua.toml").exists(),
            "`init` wrote installua.toml:\n{output}"
        );
    }

    /// The change this is here for: a re-run used to print "left alone" and
    /// exit 0, which made an upgrade that should have refreshed a stale
    /// `.luarc.json` look exactly like one that did.
    #[test]
    fn a_second_run_is_refused() {
        let dir = scratch("refused");
        assert!(init(&dir, &[]).0);

        let (passed, output) = init(&dir, &[]);
        assert!(
            !passed,
            "`init` overwrote an initialised directory:\n{output}"
        );
        assert!(output.contains("selene.toml"), "{output}");
        assert!(output.contains("nothing written"), "{output}");
    }

    /// And "nothing written" is the whole of it: not one of them moves,
    /// including the one that is not the file it stopped on.
    #[test]
    fn a_refusal_writes_nothing_at_all() {
        let dir = scratch("nothing");
        // Only one of them, so the other is absent and would be written by
        // anything that got past the check.
        std::fs::write(dir.join("selene.toml"), "mine\n").expect("plant a file");

        let (passed, _) = init(&dir, &[]);
        assert!(!passed);
        assert_eq!(
            std::fs::read_to_string(dir.join("selene.toml")).unwrap(),
            "mine\n",
            "the file in the way was rewritten"
        );
        assert!(
            !dir.join(".luarc.json").exists(),
            "a refused `init` half-initialised the directory"
        );
    }

    /// `--force` is the flag the refusal names, so it had better be the one
    /// that gets past it.
    #[test]
    fn force_overwrites() {
        let dir = scratch("force");
        std::fs::write(dir.join("selene.toml"), "mine\n").expect("plant a file");

        let (passed, output) = init(&dir, &["--force"]);
        assert!(passed, "{output}");
        assert_ne!(
            std::fs::read_to_string(dir.join("selene.toml")).unwrap(),
            "mine\n",
            "`--force` left the file alone"
        );
    }

    /// `stubs` over a `.luarc.json` holding `luarc`, both run from `dir`.
    fn stubs_over(name: &str, luarc: Option<&str>) -> String {
        let dir = scratch(name);
        if let Some(luarc) = luarc {
            std::fs::write(dir.join(".luarc.json"), luarc).expect("write the luarc");
        }
        let (passed, output) = super::monorepo::run_in(&dir, &["stubs"]);
        assert!(passed, "a luarc is a warning, never a failure: {output}");
        output
    }

    /// The meta's `tonumber` is written for a LuaLS with `basic` off. A luarc
    /// from before that, or one with the line commented out, makes it
    /// `number?` in the editor and nothing else says so.
    #[test]
    fn stubs_warns_over_a_luarc_the_meta_disagrees_with() {
        let old = installua::stubs::luarc().replace("\"basic\": \"disable\",", "");
        let output = stubs_over("luarc-old", Some(&old));
        assert!(output.contains("lacks \"basic\":\"disable\""), "{output}");

        let commented = installua::stubs::luarc()
            .replace("\"basic\": \"disable\",", "// \"basic\": \"disable\",");
        let output = stubs_over("luarc-commented", Some(&commented));
        assert!(output.contains("lacks \"basic\":\"disable\""), "{output}");
    }

    /// A user's own keys are expected, so they are not what it warns about —
    /// and neither is having no luarc, since not everyone uses LuaLS.
    #[test]
    fn stubs_is_quiet_over_a_luarc_it_agrees_with() {
        let mine = installua::stubs::luarc().replace(
            "\"diagnostics.globals\": []",
            "/* mine */ \"diagnostics.globals\": [\"x\"],\n  \"hint.enable\": true",
        );
        for (name, luarc) in [
            ("luarc-init", Some(installua::stubs::luarc())),
            ("luarc-mine", Some(mine)),
            ("luarc-none", None),
        ] {
            let output = stubs_over(name, luarc.as_deref());
            assert!(!output.contains("lacks"), "{name}: {output}");
        }
    }
}

/// A relative path means "beside the source" even when `-o` writes the script
/// somewhere else. `makensis` moved into the script's directory by default,
/// so `page.license { file = "LICENSE.txt" }` was looked up beside the `.nsi`.
#[test]
fn build_resolves_paths_beside_the_source_under_o() {
    if Command::new("makensis").arg("-VERSION").output().is_err() {
        return;
    }
    let dir = std::env::temp_dir().join("installua-build-o");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src")).expect("create the scratch directory");
    std::fs::create_dir_all(dir.join("out")).expect("create the scratch directory");
    std::fs::write(dir.join("src/LICENSE.txt"), "license\n").expect("write the license");
    std::fs::write(
        dir.join("src/install.lua"),
        "attributes { name = \"A\", outFile = \"a.exe\" }\n\
         installer { page.license { file = \"LICENSE.txt\" }, page.instFiles {}, \
         section(\"Core\", function() detailPrint(\"x\") end) }\n",
    )
    .expect("write the program");

    let (passed, output) = monorepo::run_in(&dir, &["build", "src/install.lua", "-o", "out/a.nsi"]);
    assert!(passed, "{output}");
}

/// `--makensis` names the assembler, and wins over `$MAKENSIS`: the variable
/// here names nothing, so a build that read it would fail to start. The fake
/// records its arguments, which is all the case asks — that it was the one run.
#[cfg(unix)]
#[test]
fn build_runs_the_makensis_it_is_given() {
    use std::os::unix::fs::PermissionsExt;

    let dir = std::env::temp_dir().join("installua-build-makensis");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create the scratch directory");
    let fake = dir.join("fake-makensis");
    std::fs::write(
        &fake,
        "#!/bin/sh\necho \"$@\" > \"$(dirname \"$0\")/called\"\n",
    )
    .expect("write the fake");
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755))
        .expect("make the fake executable");
    std::fs::write(dir.join("install.lua"), CLEAN).expect("write the program");

    let output = Command::new(PathBuf::from(env!("CARGO_BIN_EXE_installua")))
        .args(["build", "install.lua", "--makensis"])
        .arg(&fake)
        .env("MAKENSIS", dir.join("missing"))
        .current_dir(&dir)
        .output()
        .expect("run installua");

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let called = std::fs::read_to_string(dir.join("called")).expect("the fake was not run");
    assert!(called.contains("install.nsi"), "{called}");
}
