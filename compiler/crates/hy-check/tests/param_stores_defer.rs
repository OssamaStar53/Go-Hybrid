//! Regression tests for `walk_stmt_param_stores` defer replay:
//!
//! `Stmt::Defer` inside a callee executes at callee exit (and on early
//! `return`) in LIFO order, while explicit call arguments evaluate eagerly
//! at registration time. Evaluating deferred closures eagerly at registration
//! misses stores through outer locals assigned after the `defer`, bypassing
//! `HYB-E3003` (`may_share` freeze) and `HYB-E3006` (`const` immutability).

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
fn defer_closure_param_store_after_rebind_rejects_e3003() {
    let src = r#"
struct box_t {
    m map[string]int
}

fn stash(dst *box_t, src map[string]int) {
    var tmp map[string]int
    defer (fn() {
        dst.m = tmp
    })()
    tmp = src
}

fn worker(b box_t, done chan<- bool) {
    b.m["k"] = 2
    done <- true
}

fn main() {
    m := map[string]int{"k": 1}
    b := box_t{m: map[string]int{}}
    stash(&b, m)
    done := make(chan bool, 1)
    task worker(move b, done)
    _ = m["k"]
    <-done
}
"#;
    let r = check(src);
    assert_eq!(r.verdict, Verdict::Reject, "expected reject, got {:?}", r.diagnostics);
    assert!(
        error_codes(&r).iter().any(|c| c == "HYB-E3003"),
        "expected HYB-E3003, got {:?}",
        error_codes(&r)
    );
}

#[test]
fn defer_closure_const_store_after_rebind_rejects_e3006() {
    let src = r#"
const g = map[string]int{"k": 1}

struct box_t {
    m map[string]int
}

fn stash_const(dst *box_t) {
    var tmp map[string]int
    defer (fn() {
        dst.m = tmp
    })()
    tmp = g
}

fn reader(done chan<- int) {
    done <- g["k"]
}

fn main() {
    done := make(chan int, 1)
    task reader(done)
    b := box_t{m: map[string]int{}}
    stash_const(&b)
    b.m["k"] = 99
    _ = <-done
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
fn defer_closure_store_on_early_return_rejects_e3003() {
    let src = r#"
struct box_t {
    m map[string]int
}

fn stash(dst *box_t, src map[string]int, flag bool) {
    var tmp map[string]int
    defer (fn() {
        dst.m = tmp
    })()
    tmp = src
    if flag {
        return
    }
    tmp = map[string]int{"fresh": 0}
}

fn worker(b box_t, done chan<- bool) {
    b.m["k"] = 2
    done <- true
}

fn main() {
    m := map[string]int{"k": 1}
    b := box_t{m: map[string]int{}}
    stash(&b, m, true)
    done := make(chan bool, 1)
    task worker(move b, done)
    _ = m["k"]
    <-done
}
"#;
    let r = check(src);
    assert_eq!(r.verdict, Verdict::Reject, "expected reject, got {:?}", r.diagnostics);
    assert!(
        error_codes(&r).iter().any(|c| c == "HYB-E3003"),
        "expected HYB-E3003, got {:?}",
        error_codes(&r)
    );
}

#[test]
fn defer_closure_registered_in_branch_rejects_e3003() {
    let src = r#"
struct box_t {
    m map[string]int
}

fn stash(dst *box_t, src map[string]int, flag bool) {
    var tmp map[string]int
    if flag {
        defer (fn() {
            dst.m = tmp
        })()
    }
    tmp = src
}

fn worker(b box_t, done chan<- bool) {
    b.m["k"] = 2
    done <- true
}

fn main() {
    m := map[string]int{"k": 1}
    b := box_t{m: map[string]int{}}
    stash(&b, m, true)
    done := make(chan bool, 1)
    task worker(move b, done)
    _ = m["k"]
    <-done
}
"#;
    let r = check(src);
    assert_eq!(r.verdict, Verdict::Reject, "expected reject, got {:?}", r.diagnostics);
    assert!(
        error_codes(&r).iter().any(|c| c == "HYB-E3003"),
        "expected HYB-E3003, got {:?}",
        error_codes(&r)
    );
}

#[test]
fn defer_direct_call_eager_arg_before_param_rebind_rejects_e3003() {
    let src = r#"
struct box_t {
    m map[string]int
}

fn put(dst *box_t, src map[string]int) {
    dst.m = src
}

fn stash(dst *box_t, src map[string]int) {
    defer put(dst, src)
    src = map[string]int{"fresh": 0}
}

fn worker(b box_t, done chan<- bool) {
    b.m["k"] = 2
    done <- true
}

fn main() {
    m := map[string]int{"k": 1}
    b := box_t{m: map[string]int{}}
    stash(&b, m)
    done := make(chan bool, 1)
    task worker(move b, done)
    _ = m["k"]
    <-done
}
"#;
    let r = check(src);
    assert_eq!(r.verdict, Verdict::Reject, "expected reject, got {:?}", r.diagnostics);
    assert!(
        error_codes(&r).iter().any(|c| c == "HYB-E3003"),
        "expected HYB-E3003, got {:?}",
        error_codes(&r)
    );
}

#[test]
fn defer_closure_storing_only_fresh_map_accepts() {
    let src = r#"
struct box_t {
    m map[string]int
}

fn stash_fresh(dst *box_t, src map[string]int) {
    _ = src
    var tmp map[string]int
    defer (fn() {
        dst.m = tmp
    })()
    tmp = map[string]int{"fresh": 1}
}

fn worker(b box_t, done chan<- bool) {
    b.m["k"] = 2
    done <- true
}

fn main() {
    m := map[string]int{"k": 1}
    b := box_t{m: map[string]int{}}
    stash_fresh(&b, m)
    done := make(chan bool, 1)
    task worker(move b, done)
    _ = m["k"]
    <-done
}
"#;
    let r = check(src);
    assert_eq!(r.verdict, Verdict::Accept, "expected accept, got {:?}", r.diagnostics);
}
