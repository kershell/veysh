use veysh::packages::{
    install_plan, list_installed_plan, search_plan, uninstall_plan, update_plan, validate_registry,
    version_plan, Backend, REGISTRY,
};

const ALL_BACKENDS: [Backend; 6] = [
    Backend::Apt,
    Backend::Dnf,
    Backend::Pacman,
    Backend::Apk,
    Backend::Brew,
    Backend::Winget,
];

#[test]
fn registry_passes_full_validation() {
    validate_registry().unwrap();
    assert!(REGISTRY.len() >= 20);
}

#[test]
fn install_and_uninstall_plans_all_backends() {
    assert_eq!(
        install_plan(Backend::Apt, "python").unwrap().args,
        vec!["install", "python3"]
    );
    assert_eq!(
        install_plan(Backend::Dnf, "go").unwrap().args,
        vec!["install", "golang"]
    );
    assert_eq!(
        install_plan(Backend::Pacman, "python").unwrap().args,
        vec!["-S", "python"]
    );
    assert_eq!(
        install_plan(Backend::Apk, "git").unwrap().args,
        vec!["add", "git"]
    );
    assert_eq!(
        install_plan(Backend::Brew, "nodejs").unwrap().args,
        vec!["install", "node"]
    );
    assert_eq!(
        install_plan(Backend::Winget, "ripgrep").unwrap().args,
        vec![
            "install",
            "--id",
            "BurntSushi.ripgrep.MSVC",
            "--exact",
            "--source",
            "winget"
        ]
    );

    assert_eq!(
        uninstall_plan(Backend::Apt, "git").unwrap().args,
        vec!["remove", "git"]
    );
    assert_eq!(
        uninstall_plan(Backend::Dnf, "jq").unwrap().args,
        vec!["remove", "jq"]
    );
    assert_eq!(
        uninstall_plan(Backend::Pacman, "vim").unwrap().args,
        vec!["-R", "vim"]
    );
    assert_eq!(
        uninstall_plan(Backend::Apk, "curl").unwrap().args,
        vec!["del", "curl"]
    );
    assert_eq!(
        uninstall_plan(Backend::Brew, "node").unwrap().args,
        vec!["uninstall", "node"]
    );
    assert_eq!(
        uninstall_plan(Backend::Winget, "git").unwrap().args,
        vec![
            "uninstall",
            "--id",
            "Git.Git",
            "--exact",
            "--source",
            "winget"
        ]
    );
}

#[test]
fn aliases_resolve_consistently() {
    assert_eq!(
        install_plan(Backend::Apt, "py").unwrap(),
        install_plan(Backend::Apt, "python").unwrap()
    );
    assert_eq!(
        install_plan(Backend::Brew, "node").unwrap(),
        install_plan(Backend::Brew, "nodejs").unwrap()
    );
    assert_eq!(
        install_plan(Backend::Pacman, "github-cli").unwrap(),
        install_plan(Backend::Pacman, "gh").unwrap()
    );
    assert_eq!(
        install_plan(Backend::Apt, "rg").unwrap(),
        install_plan(Backend::Apt, "ripgrep").unwrap()
    );
}

#[test]
fn search_update_list_and_version_plans() {
    for backend in ALL_BACKENDS {
        assert!(!update_plan(backend).executable.is_empty());
        assert!(!list_installed_plan(backend).executable.is_empty());
        assert!(search_plan(backend, "json parser").is_ok());
        assert!(version_plan(backend, "git").is_ok());
    }
    assert_eq!(
        search_plan(Backend::Apt, "jq").unwrap().args,
        vec!["search", "--", "jq"]
    );
    assert_eq!(
        search_plan(Backend::Pacman, "jq").unwrap().args,
        vec!["-Ss", "--", "jq"]
    );
    assert_eq!(update_plan(Backend::Winget).args, vec!["source", "update"]);
    assert_eq!(
        list_installed_plan(Backend::Brew).args,
        vec!["list", "--versions"]
    );
}

#[test]
fn unavailable_unknown_and_injection_cases() {
    // Unix-only packages clearly report unavailability on WinGet.
    for pkg in ["tmux", "htop", "tree", "zip", "unzip", "wget"] {
        let err = install_plan(Backend::Winget, pkg).unwrap_err();
        assert!(
            err.to_string().contains("not mapped for WinGet"),
            "unexpected error for {pkg}: {err}"
        );
    }

    // Typo produces helpful suggestion.
    let typo = install_plan(Backend::Apt, "pythn").unwrap_err();
    assert!(
        typo.to_string().contains("did you mean 'python'"),
        "got: {typo}"
    );

    // Injection / flag injection rejected across all backends.
    for backend in ALL_BACKENDS {
        for bad in [
            "git; id",
            "git && whoami",
            "--assume-yes",
            "-S",
            "git\nfoo",
            "",
        ] {
            assert!(install_plan(backend, bad).is_err(), "accepted {bad:?}");
            assert!(uninstall_plan(backend, bad).is_err(), "accepted {bad:?}");
            assert!(version_plan(backend, bad).is_err(), "accepted {bad:?}");
        }
        for bad_q in ["--help", "-x", "foo; id", "a|b", ""] {
            assert!(
                search_plan(backend, bad_q).is_err(),
                "accepted query {bad_q:?}"
            );
        }
    }
}
