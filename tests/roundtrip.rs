//! End-to-end checks through the public API: Virgo source from the design
//! brief parses, and printing then re-parsing gives the same tree.

use virgo::{parse, parse_one, Sexpr, SexprKind};

/// Parses, prints, parses again, and checks the two trees have the same shape.
fn roundtrip(src: &str) -> Vec<Sexpr> {
    let first = parse(src).unwrap_or_else(|e| panic!("{src:?}: {}", e.render(src)));
    let printed: Vec<String> = first.iter().map(Sexpr::to_string).collect();
    let text = printed.join("\n");
    let second = parse(&text).unwrap_or_else(|e| panic!("{text:?}: {}", e.render(&text)));

    assert_eq!(first.len(), second.len(), "form count changed for {src:?}");
    for (a, b) in first.iter().zip(&second) {
        assert!(a.same_shape(b), "{a} did not survive a round trip as {b}");
    }
    // Printing is stable: a second print gives the same text.
    let reprinted: Vec<String> = second.iter().map(Sexpr::to_string).collect();
    assert_eq!(printed, reprinted);
    first
}

#[test]
fn function_definition_from_the_design_brief() {
    let forms = roundtrip("(define (add (x number) (y number) number)\n  (+ x y))");
    let define = &forms[0];
    assert_eq!(define.head(), Some("define"));

    // (add (x number) (y number) number): name, two typed parameters, and the
    // return type in last position.
    let signature = define.as_list().unwrap()[1].as_list().unwrap();
    assert!(signature[0].is_symbol("add"));
    assert_eq!(signature[1].to_string(), "(x number)");
    assert_eq!(signature[2].to_string(), "(y number)");
    assert!(signature.last().unwrap().is_symbol("number"));
}

#[test]
fn function_types_use_a_prefix_arrow() {
    let forms = roundtrip(
        "(define (apply-twice (f (-> number number)) (x number) number)
           (f (f x)))",
    );
    let signature = forms[0].as_list().unwrap()[1].as_list().unwrap();
    let f_type = &signature[1].as_list().unwrap()[1];
    assert_eq!(f_type.head(), Some("->"));
    assert_eq!(f_type.to_string(), "(-> number number)");
}

#[test]
fn proposed_algebraic_type_forms_parse() {
    let forms = roundtrip(
        "(define-type (maybe a) (just a) nothing)

         (define (map-maybe (f (-> a b)) (m (maybe a)) (maybe b))
           (match m
             ((just x) (just (f x)))
             (nothing  nothing)))",
    );
    assert_eq!(forms.len(), 2);
    assert_eq!(forms[0].head(), Some("define-type"));
    assert_eq!(forms[1].head(), Some("define"));
}

#[test]
fn every_kind_of_atom_survives_a_round_trip() {
    roundtrip(
        r#"
        sym -> ... set! <=
        0 -1 +2 9223372036854775807 -9223372036854775808
        1.0 -0.5 .25 1e10 1.5e-7 +inf.0 -inf.0 +nan.0
        "" "plain" "esc \" \\ \n \t \r \0 \x7; λ"
        #\a #\space #\newline #\tab #\return #\null #\x7 #\( #\; #\λ
        #t #f #true #false
        () (()) (a (b (c (d))))
        'a `(b ,c ,@d) ''e
        "#,
    );
}

#[test]
fn float_that_looks_like_an_integer_stays_a_float() {
    let form = parse_one("1.0").unwrap();
    assert_eq!(form.to_string(), "1.0");
    assert!(matches!(
        parse_one("1.0").unwrap().kind,
        SexprKind::Float(_)
    ));
    assert!(matches!(parse_one("1").unwrap().kind, SexprKind::Int(1)));
}

#[test]
fn a_whole_program() {
    let src = r#"
        ;; Greatest common divisor, with a tail call.
        (define (gcd (a number) (b number) number)
          (if (= b 0)
              a
              (gcd b (remainder a b))))

        #| Not ready yet:
           (define (lcm (a number) (b number) number) ...)
        |#

        (define (main number)
          (display "gcd: ")
          #;(display "debug")
          (display (gcd 48 18))
          (newline)
          0)
    "#;
    let forms = roundtrip(src);
    assert_eq!(forms.len(), 2);

    let main = forms[1].as_list().unwrap();
    // define, signature, then four body forms: the #; one is gone.
    assert_eq!(main.len(), 6);
    assert_eq!(main[1].to_string(), "(main number)");
}

#[test]
fn errors_report_line_and_column() {
    let src = "(define (f (x number) number)\n  (g x))\n)";
    let err = parse(src).unwrap_err();
    assert_eq!(err.render(src), "3:1: unexpected ')'");

    let src = "(display \"oops)\n";
    let err = parse(src).unwrap_err();
    assert_eq!(err.render(src), "1:10: string has no closing '\"'");

    let src = "(let [x 1] x)";
    let err = parse(src).unwrap_err();
    assert_eq!(err.render(src), "1:6: '[' is reserved; use parentheses");
}
