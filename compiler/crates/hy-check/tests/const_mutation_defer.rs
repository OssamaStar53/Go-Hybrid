//! Regression tests for `Stmt::Defer` replay in parameter/const mutation checks:
//!
//! 1. `fn_mutates_const_param` / `stmt_mutates_const_param` (`HYB-E3006`):
//!    deferred closures execute at callee exit (and on early `return`), so a
//!    write through an outer local assigned after the `defer` (`tmp = m`)
//!    mutates the `const` parameter.
//! 2. `block_mutates_param` & `collect_mutation_roots` (`HYB-E3102`):
//!    the same deferred mutation invalidates live A3 map-slot loans across
//!    helper and local-closure calls.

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
fn defer_closure_const_param_mutation_after_rebind_rejects_e3006() {
    let src = r#"
const shared = map[string]int{"k": 1}

fn sneaky_mutate(m map[string]int) {
    var tmp map[string]int
    defer (fn() {
        tmp["k"] = 2
    })()
    tmp = m
}

fn worker(done chan<- bool) {
    sneaky_mutate(shared)
    done <- true
}

fn main() {
    done := make(chan bool, 2)
    task worker(done)
    task worker(done)
    <-done
    <-done
}
"#;
    let r = check(src);
    assert_eq!(r.verdict, Verdict::Reject, "expected reject, got {:?}", r.diagnostics);
    assert!(
        error_codes(&r).iter().any(|c| c == "HYB-E3006"),
        "expected HYB-E3006, got {:?}",
        error_codes(&r)
    );
}

#[test]
fn defer_closure_const_param_mutation_on_early_return_rejects_e3006() {
    let src = r#"
const shared = map[string]int{"k": 1}

fn sneaky_mutate(m map[string]int, flag bool) {
    var tmp map[string]int
    defer (fn() {
        tmp["k"] = 2
    })()
    tmp = m
    if flag {
        return
    }
    tmp = map[string]int{"fresh": 0}
}

fn main() {
    sneaky_mutate(shared, true)
}
"#;
    let r = check(src);
    assert_eq!(r.verdict, Verdict::Reject, "expected reject, got {:?}", r.diagnostics);
    assert!(
        error_codes(&r).iter().any(|c| c == "HYB-E3006"),
        "expected HYB-E3006, got {:?}",
        error_codes(&r)
    );
}

#[test]
fn defer_closure_const_param_mutation_registered_in_branch_rejects_e3006() {
    let src = r#"
const shared = map[string]int{"k": 1}

fn sneaky_mutate(m map[string]int, flag bool) {
    var tmp map[string]int
    if flag {
        defer (fn() {
            tmp["k"] = 2
        })()
    }
    tmp = m
}

fn main() {
    sneaky_mutate(shared, true)
}
"#;
    let r = check(src);
    assert_eq!(r.verdict, Verdict::Reject, "expected reject, got {:?}", r.diagnostics);
    assert!(
        error_codes(&r).iter().any(|c| c == "HYB-E3006"),
        "expected HYB-E3006, got {:?}",
        error_codes(&r)
    );
}

#[test]
fn defer_closure_a3_slot_loan_invalidation_after_rebind_rejects_e3102() {
    let src = r#"
struct box_t {
    val int
}

fn sneaky_delete(m map[string]box_t) {
    var tmp map[string]box_t
    defer (fn() {
        delete(tmp, "a")
    })()
    tmp = m
}

fn main() {
    m := map[string]box_t{"a": box_t{val: 1}}
    p := &m["a"]
    sneaky_delete(m)
    p.val = 2
    _ = p.val
}
"#;
    let r = check(src);
    assert_eq!(r.verdict, Verdict::Reject, "expected reject, got {:?}", r.diagnostics);
    assert!(
        error_codes(&r).iter().any(|c| c == "HYB-E3102"),
        "expected HYB-E3102, got {:?}",
        error_codes(&r)
    );
}

#[test]
fn defer_closure_local_closure_mutation_roots_rejects_e3102() {
    let src = r#"
struct box_t {
    val int
}

fn main() {
    m := map[string]box_t{"a": box_t{val: 1}}
    sneaky := fn() {
        var tmp map[string]box_t
        defer (fn() {
            delete(tmp, "a")
        })()
        tmp = m
    }
    p := &m["a"]
    sneaky()
    p.val = 2
    _ = p.val
}
"#;
    let r = check(src);
    assert_eq!(r.verdict, Verdict::Reject, "expected reject, got {:?}", r.diagnostics);
    assert!(
        error_codes(&r).iter().any(|c| c == "HYB-E3102"),
        "expected HYB-E3102, got {:?}",
        error_codes(&r)
    );
}

#[test]
fn defer_direct_call_eager_const_arg_before_rebind_rejects_e3006() {
    let src = r#"
const shared = map[string]int{"k": 1}

fn do_write(m map[string]int) {
    m["k"] = 2
}

fn wrap(m map[string]int) {
    defer do_write(m)
    m = map[string]int{"fresh": 0}
}

fn main() {
    wrap(shared)
}
"#;
    let r = check(src);
    assert_eq!(r.verdict, Verdict::Reject, "expected reject, got {:?}", r.diagnostics);
    assert!(
        error_codes(&r).iter().any(|c| c == "HYB-E3006"),
        "expected HYB-E3006, got {:?}",
        error_codes(&r)
    );
}

#[test]
fn defer_closure_mutating_only_fresh_map_accepts() {
    let src = r#"
const shared = map[string]int{"k": 1}

fn safe_defer(m map[string]int) int {
    var tmp map[string]int
    defer (fn() {
        tmp["k"] = 2
    })()
    tmp = map[string]int{"fresh": 0}
    return m["k"]
}

fn main() {
    _ = safe_defer(shared)
}
"#;
    let r = check(src);
    assert_eq!(r.verdict, Verdict::Accept, "expected accept, got {:?}", r.diagnostics);
}
