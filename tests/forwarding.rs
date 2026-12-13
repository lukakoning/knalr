use std::path::Path;

use knalr::PackageIndex;

#[test]
fn groups_multi_file_chains_and_respects_the_public_boundary() {
    let mut package = PackageIndex::new("export(api)").unwrap();
    let first = r"
        api <- function(x, limit = 1) a(x, limit)
        a <- function(x, limit = 1) { return(b(x, limit)) }
        b <- function(x, limit = 1) c(x = x, limit = limit)
        c <- function(x, limit = 1) d(x, limit)
    ";
    let second = r"
        d <- function(x, limit = 1) e(x, limit)
        e <- function(x, limit = 1) f(x, limit)
        f <- function(x, limit = 1) if (x > limit) 1 else 0
    ";
    package
        .analyze_file(Path::new("R/second.R"), second)
        .unwrap();
    package.analyze_file(Path::new("R/first.R"), first).unwrap();
    let findings = package.findings();
    assert_eq!(findings.len(), 1);
    let note = &findings[0];
    assert_eq!(note.rule, "forwarding-chain");
    assert_eq!(note.arguments, 2);
    assert_eq!(
        note.chain
            .iter()
            .map(|s| s.name.as_str())
            .collect::<Vec<_>>(),
        ["a", "b", "c", "d", "e", "f"]
    );
    assert_eq!(note.chain[0].at.line, 3);
    assert_eq!(note.chain[5].path, Path::new("R/second.R"));
}

#[test]
fn ignores_adapters_dispatch_duplicates_and_nontrivial_bodies() {
    let mut package =
        PackageIndex::new("export('api')\nS3method(print, someclass, registered)").unwrap();
    let source = r"
        target <- function(x, y = 2) x + y
        api <- function(x, y = 2) target(x, y)
        print.someclass <- function(x, y = 2) target(x, y)
        registered <- function(x, y = 2) target(x, y)
        changed <- function(x, y = 1) target(x, y)
        renamed <- function(z, y = 2) target(z, y)
        computed <- function(x, y = 2) target(x, y + 1)
        swapped <- function(x, y = 2) target(y, x)
        wrong_label <- function(x, y = 2) target(x, z = y)
        checked <- function(x, y = 2) { validate(x); target(x, y) }
        unknown <- function(x, y = 2) external(x, y)
        duplicate <- function(x, y = 2) target(x, y)
        duplicate <- function(x, y = 2) target(x, y)
        dots <- function(...) more(...)
        more <- function(...) list(...)
        other <- function(x, y = 2) duplicate(x, y)
        cycle <- function(x) cycle(x)
        left <- function(x) right(x)
        right <- function(x) left(x)
        into_cycle <- function(x) left(x)
    ";
    package
        .analyze_file(Path::new("R/cases.R"), source)
        .unwrap();
    assert!(package.findings().is_empty());
}

#[test]
fn skips_uncertain_exports_but_rejects_broken_namespace_syntax() {
    let mut package = PackageIndex::new("exportPattern('^foo')").unwrap();
    let scores = package
        .analyze_file(
            Path::new("R/price.R"),
            "foo <- function(x) calc(x)\ncalc <- function(x) if (x) 1",
        )
        .unwrap();
    assert_eq!(scores[1].score, 1);
    assert!(package.findings().is_empty());
    assert!(PackageIndex::new("export(").is_err());
}
