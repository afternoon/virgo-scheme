//! Behaviour of the core language, checked through the interpreter.

use virgo::Session;

/// Runs a program and returns the printed value of each top-level expression.
fn run(src: &str) -> Vec<String> {
    Session::new()
        .run(src)
        .unwrap_or_else(|e| panic!("{src}\nfailed: {}", e.render(src)))
}

/// Runs a program that should fail and returns the rendered error.
fn error(src: &str) -> String {
    match Session::new().run(src) {
        Ok(output) => panic!("{src}\nshould have failed but gave {output:?}"),
        Err(e) => e.render(src),
    }
}

fn error_in(session: &mut Session, src: &str) -> String {
    match session.run(src) {
        Ok(output) => panic!("{src}\nshould have failed but gave {output:?}"),
        Err(e) => e.render(src),
    }
}

#[test]
fn literals() {
    assert_eq!(run("42 -7 #t #f"), ["42", "-7", "#t", "#f"]);
}

#[test]
fn arithmetic_and_comparison() {
    assert_eq!(run("(+ 1 2) (- 1 2) (* 6 7)"), ["3", "-1", "42"]);
    assert_eq!(run("(quotient 17 5) (remainder 17 5)"), ["3", "2"]);
    assert_eq!(
        run("(= 1 1) (< 1 1) (<= 1 1) (> 2 1) (>= 1 2)"),
        ["#t", "#f", "#t", "#t", "#f"]
    );
    assert_eq!(run("(not #t) (not (= 1 2))"), ["#f", "#t"]);
    assert_eq!(run("(+ (* 2 3) (- 10 (quotient 9 3)))"), ["13"]);
}

#[test]
fn if_evaluates_only_the_chosen_branch() {
    assert_eq!(run("(if #t 1 2) (if #f 1 2)"), ["1", "2"]);
    assert_eq!(run("(if #t 1 (quotient 1 0))"), ["1"]);
    assert_eq!(run("(if #f (quotient 1 0) 2)"), ["2"]);
}

#[test]
fn and_or_short_circuit() {
    assert_eq!(run("(and) (or)"), ["#t", "#f"]);
    assert_eq!(
        run("(and #t #t) (and #t #f) (or #f #f) (or #f #t)"),
        ["#t", "#f", "#f", "#t"]
    );
    assert_eq!(run("(and #f (= 0 (quotient 1 0)))"), ["#f"]);
    assert_eq!(run("(or #t (= 0 (quotient 1 0)))"), ["#t"]);
}

#[test]
fn let_binds_in_parallel() {
    assert_eq!(run("(let ((x 2) (y 3)) (* x y))"), ["6"]);
    // The inner `x` is not visible to `y`'s initialiser.
    assert_eq!(run("(let ((x 1)) (let ((x 2) (y x)) (+ x y)))"), ["3"]);
    assert_eq!(run("(let () 5)"), ["5"]);
}

#[test]
fn inner_bindings_shadow_outer_ones() {
    assert_eq!(run("(let ((x 1)) (let ((x 2)) x))"), ["2"]);
    assert_eq!(run("(let ((x 1)) (+ (let ((x 2)) x) x))"), ["3"]);
    assert_eq!(run("(let ((+ -)) (+ 5 3))"), ["2"]);
}

#[test]
fn functions() {
    let src = "
        (define (add (x number) (y number) number) (+ x y))
        (define (answer number) 42)
        (add 2 3)
        (answer)
        (add (answer) (add 1 1))";
    assert_eq!(run(src), ["5", "42", "44"]);
}

#[test]
fn recursion() {
    let src = "
        (define (fact (n number) number)
          (if (= n 0) 1 (* n (fact (- n 1)))))
        (define (fib (n number) number)
          (if (< n 2) n (+ (fib (- n 1)) (fib (- n 2)))))
        (fact 10)
        (fact 20)
        (fib 20)";
    assert_eq!(run(src), ["3628800", "2432902008176640000", "6765"]);
}

#[test]
fn functions_can_be_used_before_they_are_defined() {
    let src = "
        (even? 10)
        (define (even? (n number) boolean) (if (= n 0) #t (odd? (- n 1))))
        (define (odd? (n number) boolean) (if (= n 0) #f (even? (- n 1))))
        (odd? 7)";
    assert_eq!(run(src), ["#t", "#t"]);
}

#[test]
fn lambdas_and_closures() {
    assert_eq!(run("((lambda (x) (* x x)) 7)"), ["49"]);
    assert_eq!(run("((lambda () 5))"), ["5"]);
    let src = "
        (define (adder (n number) (-> number number))
          (lambda (x) (+ x n)))
        (define (twice (f (-> number number)) (x number) number)
          (f (f x)))
        ((adder 3) 4)
        (twice (adder 10) 1)
        (let ((add5 (adder 5)) (add7 (adder 7))) (+ (add5 0) (add7 0)))";
    assert_eq!(run(src), ["7", "21", "12"]);
}

#[test]
fn closures_capture_the_variable_in_scope_where_they_were_made() {
    let src = "
        (define (make (x number) (-> number))
          (lambda () x))
        (let ((x 1))
          (let ((get (make 99)))
            (let ((x 2))
              (get))))";
    assert_eq!(run(src), ["99"]);
}

#[test]
fn built_ins_are_values() {
    let src = "
        (define (apply2 (f (-> number number number)) (a number) (b number) number)
          (f a b))
        (apply2 + 3 4)
        (apply2 * 3 4)
        (apply2 quotient 12 4)";
    assert_eq!(run(src), ["7", "12", "3"]);
}

#[test]
fn functions_print_as_procedures() {
    assert_eq!(
        run("(lambda (x) (+ x 1)) +"),
        ["#<procedure>", "#<procedure>"]
    );
    assert_eq!(run("(define (f number) 1) f"), ["#<procedure>"]);
}

#[test]
fn tail_calls_do_not_grow_the_stack() {
    let src = "
        (define (count (n number) (acc number) number)
          (if (= n 0) acc (count (- n 1) (+ acc 1))))
        (count 3000000 0)";
    assert_eq!(run(src), ["3000000"]);
}

#[test]
fn mutual_tail_calls_do_not_grow_the_stack() {
    let src = "
        (define (even? (n number) boolean) (if (= n 0) #t (odd? (- n 1))))
        (define (odd? (n number) boolean) (if (= n 0) #f (even? (- n 1))))
        (even? 1000001)";
    assert_eq!(run(src), ["#f"]);
}

#[test]
fn tail_calls_through_let_and_closures() {
    let src = "
        (define (loop (n number) (k (-> number number)) number)
          (if (= n 0)
              (k 0)
              (let ((m (- n 1)))
                (loop m k))))
        (loop 1000000 (lambda (x) (+ x 1)))";
    assert_eq!(run(src), ["1"]);
}

#[test]
fn deep_recursion_that_is_not_a_tail_call_works() {
    let src = "
        (define (sum-to (n number) number)
          (if (= n 0) 0 (+ n (sum-to (- n 1)))))
        (sum-to 50000)";
    assert_eq!(run(src), ["1250025000"]);
}

#[test]
fn runaway_recursion_is_an_error_not_a_crash() {
    let src = "(define (forever (n number) number) (+ 1 (forever n)))\n(forever 0)";
    let mut session = Session::new();
    session.interpreter_mut().set_max_stack(10_000);
    let e = session.run(src).unwrap_err();
    assert_eq!(e.to_string(), "stack overflow");
}

#[test]
fn arithmetic_errors() {
    assert_eq!(error("(quotient 1 0)"), "1:1: division by zero");
    assert_eq!(error("(+ 1\n   (remainder 5 0))"), "2:4: division by zero");
    assert_eq!(error("(+ 9223372036854775807 1)"), "1:1: integer overflow");
    assert_eq!(error("(* 4611686018427387904 2)"), "1:1: integer overflow");
    assert_eq!(error("(- -9223372036854775808 1)"), "1:1: integer overflow");
}

#[test]
fn output_before_an_error_is_kept() {
    let mut seen = Vec::new();
    let result = Session::new().eval("1 2 (quotient 1 0) 3", &mut |outcome| {
        if let virgo::Outcome::Value { value, .. } = outcome {
            seen.push(value.to_string());
        }
    });
    assert!(result.is_err());
    assert_eq!(seen, ["1", "2"]);
}

#[test]
fn a_syntax_or_type_error_anywhere_means_nothing_runs() {
    for bad in ["(if)", "(+ 1 #t)"] {
        let mut session = Session::new();
        let mut count = 0;
        let src = format!("(define (f number) 1) (f) {bad}");
        let result = session.eval(&src, &mut |_| count += 1);
        assert!(result.is_err());
        assert_eq!(count, 0);
        // `f` was not defined either.
        assert_eq!(error_in(&mut session, "(f)"), "1:2: unknown variable `f`");
    }
}

#[test]
fn type_errors_are_caught_before_anything_runs() {
    // The division by zero is never reached.
    assert_eq!(
        error("(quotient 1 0) (if 1 2 3)"),
        "1:20: `if` condition must be a boolean, found number"
    );
    assert_eq!(
        error("(define (f (x number) boolean) x)"),
        "1:32: `f` is declared to return boolean, but its body has type number"
    );
}

#[test]
fn outcomes_carry_types() {
    let mut seen = Vec::new();
    Session::new()
        .eval(
            "(define (inc (x number) number) (+ x 1)) (inc 1) (= 1 2) inc",
            &mut |outcome| {
                seen.push(match outcome {
                    virgo::Outcome::Defined { name, ty } => format!("{name} : {ty}"),
                    virgo::Outcome::Value { value, ty } => format!("{value} : {ty}"),
                })
            },
        )
        .unwrap();
    assert_eq!(
        seen,
        [
            "inc : (-> number number)",
            "2 : number",
            "#f : boolean",
            "#<procedure> : (-> number number)"
        ]
    );
}

#[test]
fn redefining_a_function_with_another_type_is_rejected() {
    let mut session = Session::new();
    session
        .run("(define (step (x number) number) (+ x 1))")
        .unwrap();
    assert_eq!(
        error_in(&mut session, "(define (step (x boolean) number) 1)"),
        "1:10: `step` already has type (-> number number); \
         redefining it with a different type is not supported yet"
    );
    assert_eq!(session.run("(step 1)").unwrap(), ["2"]);
}

#[test]
fn deeply_nested_expressions_are_handled() {
    let depth = virgo::syntax::MAX_EXPR_DEPTH;
    let nested = format!("{}#t{}", "(not ".repeat(depth), ")".repeat(depth));
    assert_eq!(run(&nested), ["#t"]);
    let chain = format!("(and {})", "#t ".repeat(depth));
    assert_eq!(run(&chain), ["#t"]);
}

#[test]
fn definitions_persist_across_calls_to_a_session() {
    let mut session = Session::new();
    assert!(session
        .run("(define (inc (x number) number) (+ x 1))")
        .unwrap()
        .is_empty());
    assert_eq!(session.run("(inc 41)").unwrap(), ["42"]);
}

#[test]
fn redefining_a_function_updates_its_callers() {
    let mut session = Session::new();
    session
        .run(
            "(define (step (x number) number) (+ x 1))
             (define (twice (x number) number) (step (step x)))",
        )
        .unwrap();
    assert_eq!(session.run("(twice 0)").unwrap(), ["2"]);
    session
        .run("(define (step (x number) number) (+ x 10))")
        .unwrap();
    assert_eq!(session.run("(twice 0)").unwrap(), ["20"]);
}

#[test]
fn definition_errors() {
    assert_eq!(
        error("(define (+ (a number) (b number) number) a)"),
        "1:10: `+` is built in and cannot be redefined"
    );
    assert_eq!(
        error("(define (f number) 1)\n(define (f number) 2)"),
        "2:10: `f` is defined more than once"
    );
}
