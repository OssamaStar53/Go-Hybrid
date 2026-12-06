//! Regression tests for `Stmt::Defer` replay and named-return overwrites in
//! the A5 fourth check-site (`HYB-E3013` in `builtins.rs`):
//!
//! 1. `closure_writes_captured`: deferred closures execute at exit (LIFO) and
//!    on early `return`, so writes through outer locals assigned after `defer`
//!    (`tmp = m`) or via LIFO defer chains mutate captured state.
//! 2. `expr_method_escape`: a closure factory with a named return parameter
//!    (`fn make_cb(...) (cb callback)`) can overwrite `cb` inside a `defer`
//!    even after an explicit `return fn() {}` or after an intervening `cb = fn() {}`
//!    before a naked `return`.

use hy_check::{check_file, CheckResult, Verdict};
use hy_diag::Severity;
use hy_syntax::parse_file;

fn check(src: &str) -> CheckResult {
    let parsed = parse_file("<test>", src).expect("unexpected parse errors");
    check_file(&parsed)
}

fn error_codes(r: &CheckResult) -> Vec<String> {
    r.diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .map(|d| d.code.clone())
        .collect()
}

#[test]
fn inline_escaping_closure_defer_rebind_rejects_e3013() {
    let src = r#"
import "time"

fn main() {
    m := map[string]int{"k": 1}
    _ = time.after_func(time.millisecond, fn() {
        var tmp map[string]int
        defer (fn() {
            tmp["k"] = 2
        })()
        tmp = m
    })
    m["k"] = 3
}
"#;
    let r = check(src);
    let codes = error_codes(&r);
    assert_eq!(r.verdict, Verdict::Reject, "expected Reject, got {codes:?}");
    assert!(
        codes.iter().any(|c| c == "HYB-E3013"),
        "expected HYB-E3013, got {codes:?}"
    );
}

#[test]
fn inline_escaping_closure_lifo_defer_chain_rejects_e3013() {
    let src = r#"
import "time"

fn main() {
    m := map[string]int{"k": 1}
    _ = time.after_func(time.millisecond, fn() {
        var tmp map[string]int
        defer (fn() {
            tmp["k"] = 2
        })()
        defer (fn() {
            tmp = m
        })()
    })
    m["k"] = 3
}
"#;
    let r = check(src);
    let codes = error_codes(&r);
    assert_eq!(r.verdict, Verdict::Reject, "expected Reject, got {codes:?}");
    assert!(
        codes.iter().any(|c| c == "HYB-E3013"),
        "expected HYB-E3013, got {codes:?}"
    );
}

#[test]
fn inline_escaping_closure_defer_early_return_rejects_e3013() {
    let src = r#"
import "time"

fn run(cond bool) {
    m := map[string]int{"k": 1}
    _ = time.after_func(time.millisecond, fn() {
        var tmp map[string]int
        defer (fn() {
            tmp["k"] = 2
        })()
        if cond {
            tmp = m
            return
        }
        tmp = map[string]int{}
    })
    m["k"] = 3
}
"#;
    let r = check(src);
    let codes = error_codes(&r);
    assert_eq!(r.verdict, Verdict::Reject, "expected Reject, got {codes:?}");
    assert!(
        codes.iter().any(|c| c == "HYB-E3013"),
        "expected HYB-E3013, got {codes:?}"
    );
}

#[test]
fn named_return_defer_overwrite_after_explicit_return_rejects_e3013() {
    let src = r#"
import "time"

type callback = fn()

fn make_cb(m map[string]int) (cb callback) {
    defer (fn() {
        cb = fn() {
            m["k"] = 2
        }
    })()
    return fn() {}
}

fn main() {
    m := map[string]int{"k": 1}
    f := make_cb(m)
    _ = time.after_func(time.millisecond, f)
    m["k"] = 3
}
"#;
    let r = check(src);
    let codes = error_codes(&r);
    assert_eq!(r.verdict, Verdict::Reject, "expected Reject, got {codes:?}");
    assert!(
        codes.iter().any(|c| c == "HYB-E3013"),
        "expected HYB-E3013, got {codes:?}"
    );
}

#[test]
fn named_return_defer_overwrite_after_naked_return_rebind_rejects_e3013() {
    let src = r#"
import "time"

type callback = fn()

fn make_cb(m map[string]int) (cb callback) {
    defer (fn() {
        cb = fn() {
            m["k"] = 2
        }
    })()
    cb = fn() {}
    return
}

fn main() {
    m := map[string]int{"k": 1}
    f := make_cb(m)
    _ = time.after_func(time.millisecond, f)
    m["k"] = 3
}
"#;
    let r = check(src);
    let codes = error_codes(&r);
    assert_eq!(r.verdict, Verdict::Reject, "expected Reject, got {codes:?}");
    assert!(
        codes.iter().any(|c| c == "HYB-E3013"),
        "expected HYB-E3013, got {codes:?}"
    );
}

#[test]
fn named_return_defer_overwrite_with_post_defer_alias_rejects_e3013() {
    let src = r#"
import "time"

type callback = fn()

fn make_cb(m map[string]int) (cb callback) {
    var tmp map[string]int
    defer (fn() {
        cb = fn() {
            tmp["k"] = 2
        }
    })()
    tmp = m
    return fn() {}
}

fn main() {
    m := map[string]int{"k": 1}
    f := make_cb(m)
    _ = time.after_func(time.millisecond, f)
    m["k"] = 3
}
"#;
    let r = check(src);
    let codes = error_codes(&r);
    assert_eq!(r.verdict, Verdict::Reject, "expected Reject, got {codes:?}");
    assert!(
        codes.iter().any(|c| c == "HYB-E3013"),
        "expected HYB-E3013, got {codes:?}"
    );
}

#[test]
fn inline_escaping_closure_defer_eager_arg_still_rejects_e3013() {
    let src = r#"
import "time"

fn main() {
    m := map[string]int{"k": 1}
    _ = time.after_func(time.millisecond, fn() {
        tmp := m
        defer (fn(x map[string]int) {
            x["k"] = 2
        })(tmp)
        tmp = map[string]int{}
    })
    m["k"] = 3
}
"#;
    let r = check(src);
    let codes = error_codes(&r);
    assert_eq!(r.verdict, Verdict::Reject, "expected Reject, got {codes:?}");
    assert!(
        codes.iter().any(|c| c == "HYB-E3013"),
        "expected HYB-E3013, got {codes:?}"
    );
}

#[test]
fn inline_escaping_closure_defer_fresh_local_accepts() {
    let src = r#"
import "time"

fn main() {
    m := map[string]int{"k": 1}
    _ = time.after_func(time.millisecond, fn() {
        var tmp map[string]int
        defer (fn() {
            tmp["k"] = 2
        })()
        tmp = map[string]int{}
        _ = m["k"]
    })
}
"#;
    let r = check(src);
    let codes = error_codes(&r);
    assert_eq!(r.verdict, Verdict::Accept, "expected Accept, got {codes:?}");
}

#[test]
fn named_return_defer_non_mutating_closure_accepts() {
    let src = r#"
import "time"

type callback = fn()

fn make_cb(m map[string]int) (cb callback) {
    defer (fn() {
        cb = fn() {
            _ = m["k"]
        }
    })()
    return fn() {}
}

fn main() {
    m := map[string]int{"k": 1}
    f := make_cb(m)
    _ = time.after_func(time.millisecond, f)
}
"#;
    let r = check(src);
    let codes = error_codes(&r);
    assert_eq!(r.verdict, Verdict::Accept, "expected Accept, got {codes:?}");
}
