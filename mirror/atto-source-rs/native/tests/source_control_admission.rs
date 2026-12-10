//! Reject raw terminal-control bytes before comment preprocessing.
use oreslang_source_rs::frontend;

#[test]
fn rejects_esc_and_del_in_comments_and_source_regions() {
    for control in ['\u{001b}', '\u{007f}'] {
        for source in [
            format!("fnc main():int{{/*{control}*/return 42;}}"),
            format!("fnc main():int{{return 42;}}//{control}"),
            format!("fnc main():int{{return 42;}}/*{control}*/"),
        ] {
            let expected = source.find(control).unwrap();
            let e = frontend::parse(&source).expect_err("raw terminal controls must be denied");
            assert_eq!(e.class, "invalid_source_control");
            assert_eq!(e.offset, expected);
        }
    }
}

#[test]
fn rejects_nul_and_reports_first_forbidden_byte() {
    for (source, expected_class) in [
        ("\u{001b}\0", "invalid_source_control"),
        ("\0\u{007f}", "source_admission"),
        ("x\r\n\u{007f}\0", "invalid_source_control"),
    ] {
        let expected = source
            .as_bytes()
            .iter()
            .position(|b| matches!(*b, 0 | 0x1b | 0x7f))
            .unwrap();
        let e = frontend::parse(source).expect_err("forbidden source byte must be denied");
        assert_eq!(e.class, expected_class);
        assert_eq!(e.offset, expected);
    }
}

#[test]
fn preserves_valid_whitespace_and_utf8_comments() {
    frontend::parse("/* café 😀 */ fnc main():int{\r\n\treturn 42;\r\n}")
        .expect("ordinary whitespace and valid UTF-8 comments must remain valid");
}
