use knalr::{Advisory, analyze};

#[test]
fn chains_keep_distinct_tests_and_avoid_duplicate_notes() {
    let notes = |body: &str| {
        analyze(&format!("f <- function() {{ {body} }}")).unwrap()[0].review_notes(None)
    };
    for code in [
        "if(a) { x <- 1; y <- 2 }; if(x && y) act()",
        "if(a) x <- 1; if(x) y <- 2; work(); if(y) act()",
        "if(a) x <- 1; if(x) { y <- 2; return() }; if(y) act()",
        "if(a) x <- 1; if(x) y <- 2; function() if(y) act()",
    ] {
        assert!(notes(code).is_empty(), "{code}");
    }
    assert!(matches!(
        notes("if(a) { x <- 1; y <- 2 }; if(x && y) x <- 2; if(x) act()").as_slice(),
        [Advisory::DependentTests { name, .. }] if name == "x"
    ));
    let mixed = notes("if(a) x <- 1; if(x) x <- 2; if(x) z <- 3; if(z) act()");
    assert!(matches!(mixed.as_slice(), [Advisory::DependencyChain { links }] if links.len() == 3));
}

#[test]
fn links_are_local_to_consecutive_tests_and_do_not_change_the_score() {
    let source = "f <- function() {
        if (a) { x <- 1; obj$ok <- TRUE } else y <- 2
        # A comment can separate adjacent decisions.
        if (isTRUE(obj$ok) && x > 0 && x < y) 4 -> z
        if (z) act()
    }";
    let r = analyze(source).unwrap();
    assert_eq!((r[0].score, r[0].max_depth), (5, 1));
    let mut links: Vec<_> = r[0]
        .observations
        .iter()
        .map(|o| {
            assert_eq!(o.kind, "dependent test");
            (
                o.name.as_deref().unwrap(),
                o.at.line,
                o.related_at.unwrap().line,
            )
        })
        .collect();
    links.sort();
    assert_eq!(
        links,
        [("obj$ok", 4, 2), ("x", 4, 2), ("y", 4, 2), ("z", 5, 4)]
    );
}

#[test]
fn names_in_unrelated_positions_or_exiting_branches_do_not_link() {
    for pair in [
        "if(a) x <- 1; if(y) 2",
        "if(a) x <- 1; work(); if(x) 2",
        "if(a) x <- 1; if(obj$x) 2",
        "if(a) obj$x <- 1; if(obj$y) 2",
        "if(a) x <- 1; if(check(x = y)) 2",
        "if(a) x <- 1; if(check(function() x)) 2",
        "if(a) x <- 1; if(check(quote(x))) 2",
        "if(a) x <- 1; if((x <- TRUE)) 2",
        "if(a) { x <- 1; return(x) }; if(x) 2",
        "if(a) { x <- 1; base::stop() }; if(x) 2",
        "for(i in xs) {if(a) { x <- i; next }; if(x) 2}",
    ] {
        let r = analyze(&format!("f <- function() {{ {pair} }}")).unwrap();
        assert!(
            r.iter()
                .flat_map(|r| &r.observations)
                .all(|o| o.kind != "dependent test"),
            "{pair}"
        );
    }
}
