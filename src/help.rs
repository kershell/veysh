pub const HELP: &str = "Veysh v0.4.0-beta.1 — One shell. One workspace. Every OS.

Language:
  set NAME to EXPR                      Assign variable (string, int, bool, list)
  append EXPR to LIST                   Append value to list variable
  print EXPR [, EXPR...]                Evaluate and print expressions
  say TEXT... | echo TEXT...            Print words (supports $var / ${var})
  if COND ... [elif/else ...] end       Conditional block (supports 'python is missing')
  for VAR in ITERABLE ... end           Loop over files, lists, or '1 to 5'
  while COND ... end                    Conditional loop (break / continue)
  fn NAME(a, b) ... return X ... end    Reusable function
  load FILE.vey                         Load and run a reusable setup script

Files & Text:
  show location | pwd                   Print working directory
  enter PATH | cd PATH                  Change directory
  list files [in PATH] | ls [-a|-l]     List directory entries
  create folder PATH | mkdir PATH       Create directory (and parents)
  create file PATH [with TEXT] | touch  Create a new file (non-overwrite)
  write EXPR to PATH [--apply]          Write file (non-overwrite unless --apply)
  append EXPR to file PATH              Append text line to file
  read FILE | cat FILE                  Read file contents
  copy SRC to DEST | cp SRC DEST        Copy regular file (never overwrites)
  move SRC to DEST | mv SRC DEST        Move file/folder (never overwrites)
  rename SRC to NEW_NAME                Rename inside same folder (never overwrites)
  remove file PATH [--apply] | rm       Preview/remove regular file (no recursion)
  find files [in PATH] ending with SFX  Recursive file search (skips symlinks)
  search [-i] TEXT [in PATH] | grep     Search UTF-8 files or pipeline input
  replace OLD with NEW [in FILE] [--apply]  Preview/apply literal text replacement

Archives & Network:
  compress SRC to ARCHIVE [--preview]   Create .tar, .tar.gz, .tgz, .gz, or .zip
  extract ARCHIVE [to DEST] [--preview] Safe extract (zip-slip/overwrite protected)
  download URL to DEST [--preview]      HTTP (native TCP) or HTTPS (curl TLS 1.2+)

System, Env & Paths:
  show disk usage [PATH] | du [PATH]    Directory size & filesystem free space
  show memory usage | free              RAM & swap usage (native /proc on Linux)
  show running processes | ps           Process list (native /proc on Linux)
  env [NAME] | show env [NAME]          Inspect environment variables
  set env NAME to VALUE | unset NAME    Set/unset scoped env var for commands
  path join|parent|name|stem|ext|normalize|abs|exists ARGS...
  which PROGRAM                         Locate native executable on PATH

Packages (apt, dnf, pacman, apk, Homebrew, WinGet):
  install PKG [--apply]                 Preview or install from validated registry
  uninstall PKG [--apply]               Preview or uninstall package
  search package QUERY                  Search native package manager
  update packages [--apply]             Preview or refresh package index
  list installed | list registry        List installed or supported packages
  version [PKG] | package info PKG      Inspect Veysh or package version & mapping

Pipelines & Utilities:
  STAGE | where contains|starts with|ends with TEXT
  STAGE | sort [-r] | reverse | unique | count [lines|words|chars] | head N | tail N
  STAGE | upper | lower | trim | search TEXT | replace OLD with NEW
  run PROGRAM [ARGUMENTS...]            Execute native binary directly (no shell string)
  history [N | clear] | vars | functions | banner [show|reset|off|on] | help [TOPIC] | exit

Workspace & Tasks (veysh.toml):
  init [NAME] [--apply]                 Create starter veysh.toml manifest
  doctor                                Check tools, versions, folders, env & tasks
  setup [--apply] [--trust] [--install] Preview or apply idempotent workspace setup
  trust | untrust                       Record/revoke veysh.toml SHA-256 trust
  tasks | list tasks                    List reusable tasks from veysh.toml
  task NAME [--preview] [--trust]       Preview or run task (with dependencies)
  check tool NAME [>=VERSION]           Verify tool installation & minimum version
  load env                              Load [env] from veysh.toml into session
  hash FILE                             Compute SHA-256 checksum

Help topics: language, workspace, tasks, files, text, archives, network, system,
             packages, env, paths, pipelines, scripts, aliases, safety.
";

pub fn contextual_help(topic: &str) -> String {
    match topic.to_lowercase().as_str() {
        "language" | "vars" | "variables" | "loops" | "if" | "for" | "while" | "fn"
        | "function" | "set" => "Language Engine (help language):
  Variables:    set name to \"Junaid\"
                set count to 42
                set ready to true
                set items to [\"a\", \"b\", \"c\"]
                append \"d\" to items
                print items[0], length of items, type of count
  Conditions:   if python is missing
                    install python
                elif file \"README.md\" exists
                    say \"Found README\"
                else
                    say \"Ready\"
                end
  Loops:        for file in files ending with \".txt\"
                    print file
                end
                for i in 1 to 5
                    print i
                end
                while count > 0
                    set count to count - 1
                end
  Functions:    fn greet(person)
                    return \"Hello, \" + person
                end
                print greet(\"Junaid\")
  Notes:        Put spaces around '-' and '/' operators (e.g., count - 1) because
                hyphens and slashes are valid in bare paths, flags, and URLs.
                Backslashes inside quotes are literal for Windows paths.
"
        .into(),
        "files" | "copy" | "move" | "rename" | "remove" | "rm" | "cp" | "mv" | "mkdir"
        | "create" | "read" | "write" => "Files & Directories (help files):
  create folder Projects               mkdir -p Projects
  create file notes.txt with \"hi\"      touch notes.txt
  write \"hello\" to notes.txt           Refuses overwrite unless --apply
  append \"more\" to file notes.txt      Appends a line to notes.txt
  read notes.txt                       cat notes.txt
  copy notes.txt to backup.txt         cp notes.txt backup.txt (non-overwrite)
  move backup.txt to archive/          mv backup.txt archive/ (non-overwrite)
  rename notes.txt to journal.txt      Rename within the same folder only
  remove file journal.txt              Previews deletion (bytes & path)
  remove file journal.txt --apply      Deletes regular file (never symlinks/dirs)
  find files [in src] ending with .rs  Recursive search, skipping symlinks
  find files [in src] containing test  Substring filename match
"
        .into(),
        "text" | "search" | "grep" | "replace" => "Text Search & Replace (help text):
  search \"TODO\" in src                 Recursive UTF-8 search (skips binaries)
  search -i \"error\" in app.log         Case-insensitive search
  grep -i \"todo\" src                   Familiar alias
  replace \"old\" with \"new\" in a.txt    Previews match count & sample lines
  replace \"old\" with \"new\" in a.txt --apply  Atomically rewrites UTF-8 file
  read app.log | search \"WARN\" | head 5
  read app.log | replace \"foo\" with \"bar\"
"
        .into(),
        "archives" | "compress" | "extract" | "zip" | "tar" | "gz" => "Archives (help archives):
  Supported: .tar, .tar.gz, .tgz, .gz (single file), .zip
  Implementation: pure Rust RFC 1951 DEFLATE, ustar/LongLink tar, PKZIP UTF-8.
  compress src to src.tar.gz           Create archive (never overwrites)
  compress notes.txt to notes.gz       Single-file gzip
  compress src to src.zip --preview    Inspect entries without writing
  extract src.zip to out/              Safe extract into out/
  extract src.tar.gz --preview         List entries without extracting
  Security: blocks zip-slip ('..'), absolute paths, drive letters, symlinks,
            overwrites, and enforces entry-count / size limits against bombs.
"
        .into(),
        "network" | "download" | "http" | "https" => "Network Downloads (help network):
  download URL to DEST [--preview]
  - http:// uses native Rust TCP with timeouts, chunked decoding, and <= 5 redirects.
  - https:// uses system curl (--proto =https --tlsv1.2 -- before URL, no shell).
  - Refuses file:// or unknown schemes, control chars, and existing destinations.
  - Writes atomically via a temporary file so failed downloads leave no partial file.
"
        .into(),
        "system" | "disk" | "du" | "memory" | "free" | "ps" | "processes" => {
            "System Inspection (help system):
  show disk usage [PATH] | du [PATH]   Directory size, file counts, largest entries,
                                       and filesystem total/used/free space
  show memory usage | free             Reads /proc/meminfo on Linux; sysctl/vm_stat
                                       on macOS; Get-CimInstance on Windows
  show running processes | ps          Reads /proc on Linux; ps on macOS; tasklist
                                       on Windows (pipeable with | search)
"
            .into()
        }
        "packages" | "install" | "uninstall" | "update" | "package" | "pkg" => {
            "Universal Package Manager (help packages):
  Backends: apt-get, dnf, pacman, apk (Linux), Homebrew (macOS), WinGet (Windows)
  install PKG [--apply]                Preview or install from validated registry
  uninstall PKG [--apply]              Preview or remove package
  update packages [--apply]            Preview or refresh package index
  search package QUERY                 Search native package manager directly
  list installed                       List installed native packages
  list registry                        Show all validated cross-platform mappings
  package info PKG                     Show mappings across all 6 backends
  version PKG                          Check installed tool or package version
  Safety: Veysh never silently elevates privileges (no sudo/gsudo) and never
          runs installs, removals, or updates without explicit --apply.
"
            .into()
        }
        "env" | "unset" => "Environment Variables (help env):
  env | show env                       List environment variables (sorted)
  env NAME | show env NAME             Print single variable value
  set env NAME to VALUE                Set scoped variable (passed to run commands)
  unset NAME | remove env NAME         Unset scoped variable
  In expressions: set h to env \"HOME\"
"
        .into(),
        "paths" | "path" => "Portable Path Helpers (help paths):
  path join \"src\" \"main.rs\"            Join path segments natively
  path parent \"a/b/c.txt\"              Parent directory
  path name \"a/b/c.txt\"                Filename with extension
  path stem \"a/b/c.txt\"                Filename without extension
  path ext \"a/b/c.txt\"                 File extension
  path normalize \"a/b/../c\"            Lexical cleanup (supports Windows C:\\...)
  path abs \"README.md\"                 Absolute/canonical path
  path exists \"README.md\"              true / false
"
        .into(),
        "pipelines" | "where" | "filter" | "sort" | "head" | "tail" | "count" | "wc" => {
            "Portable Pipelines (help pipelines):
  Pipelines pass structured lines safely without invoking Bash/cmd:
    list files | where ends with \".rs\" | sort
    read notes.txt | search -i \"todo\" | count lines
    show running processes | search \"veysh\"
    run git log | head 5
    set hits to read notes.txt | search \"ERROR\"
  Stages: where contains|starts with|ends with, filter, sort [-r], reverse,
          unique, count [lines|words|chars], wc [-l|-w|-c], head N, tail N,
          upper, lower, trim, search [-i], replace OLD with NEW.
  Chaining two 'run' commands connects direct OS pipes (no shell string).
"
            .into()
        }
        "scripts" | "load" | "source" | "repl" | "history" => {
            "Scripts & Developer Experience (help scripts):
  veysh FILE.vey [ARGS...]             Run script (ARGS variable holds CLI args)
  veysh --check FILE.vey               Validate syntax without executing
  veysh --highlight FILE.vey           Print syntax-highlighted script
  veysh -c \"COMMAND\"                   Run one command or ';'-separated sequence
  load \"helpers.vey\"                   Reuse functions/vars from another script
  history [N | clear]                  Persistent history (~/.veysh_history)
  veysh --banner | --no-banner         Force-show or suppress welcome screen
  banner [show|reset|off|on]           Replay, reset, disable, or enable banner
  Set VEYSH_NO_BANNER=1 or CI=1 to suppress the first-launch welcome screen.
  Interactive Unix TTY supports live syntax highlighting, Tab completion,
  Up/Down history, Ctrl+R reverse search, cursor editing, and multi-line blocks.
"
            .into()
        }
        "aliases" => "Supported Familiar Aliases (help aliases):
  echo -> say       pwd -> show location     cd -> enter
  ls [-a|-l|-la]    mkdir [-p]               touch -> create file
  cat -> read       cp -> copy               mv -> move
  rm -> remove file grep -> search           wc -> count
  du -> disk usage  free -> memory usage     ps -> show running processes
  uniq -> unique    source -> load
  Note: This is a portable subset, NOT full Bash compatibility.
"
        .into(),
        "workspace" | "init" | "doctor" | "setup" | "trust" | "untrust" | "manifest" => {
            "Universal Workspace (help workspace):
  veysh init [--name N] [--apply]       Create starter veysh.toml (non-overwrite)
  veysh doctor                          Read-only check of tools, versions, folders,
                                        env vars, manifest SHA-256 trust, and tasks
  veysh setup                           Preview workspace changes & install plans
  veysh setup --apply                   Create missing folders & load [env] (idempotent)
  veysh setup --apply --trust --install Explicitly approve native package installs
  veysh trust | untrust                 Manage SHA-256 trust in ~/.veysh_trusted_manifests
  check tool python \">=3.11\"             Verify a tool satisfies a version constraint
  In conditions:  if tool \"python\" meets \">=3.11\" ... end
  load env                              Load [env] from veysh.toml into current session
  Security: Manifests are untrusted by default. Relative paths only (no '..', absolute
            paths, or drive letters). Never silently installs software or elevates.
"
            .into()
        }
        "tasks" | "task" => "Portable Tasks (help tasks):
  Define tasks in veysh.toml:
    [tasks.check]
    description = \"Verify workspace\"
    commands = [\"say Checking...\", \"list files\"]

    [tasks.build]
    description = \"Build after checks\"
    depends_on = [\"check\"]
    cwd = \".\"
    env = { MODE = \"release\" }
    commands = [\"print env \\\"MODE\\\"\"]

  Commands:
    tasks | list tasks                  List all defined tasks & dependencies
    task NAME --preview                 Show dependency order & commands without running
    task NAME [--trust]                 Execute task (requires trusted manifest)
    run task NAME [--preview] [--trust] Equivalent English-like syntax
  Circular dependencies are detected and rejected with the exact cycle chain.
"
        .into(),
        "safety" | "security" => "Safety & Security Guarantees (help safety):
  - #![forbid(unsafe_code)] across the entire crate.
  - Zero shell-string command injection: direct Command::new argv execution.
  - Non-overwrite defaults for copy, move, rename, write, compress, extract, download.
  - Explicit --apply required for install, uninstall, update, remove, replace, write.
  - Never silently elevates privileges (no sudo/doas/runas).
  - Archive extraction blocks '..', absolute paths, drive letters, symlinks, and bombs.
  - External commands invoked via 'run' are NOT sandboxed; only run trusted binaries.
"
        .into(),
        other => format!(
            "No dedicated help topic for '{other}'.\n\
             Available topics: language, workspace, tasks, files, text, archives, network, system,\n\
             packages, env, paths, pipelines, scripts, aliases, safety.\n\n{HELP}"
        ),
    }
}
