//! Contrato R11 (tmp/test-first/E5-simbolos/casos.md).

use reviewlens_symbols::{Lang, SymbolKind, enclosing};

const RUBY: &str = "module Billing
  class Invoice
    def total
      items.sum(&:price)
    end

    def self.build(attrs)
      new(attrs)
    end
  end
end
";

#[test]
fn ruby_method_class_and_module() {
    let m = enclosing(Lang::Ruby, RUBY, 4, Some(SymbolKind::Method)).unwrap();
    assert_eq!((m.name.as_str(), m.start_line, m.end_line), ("total", 3, 5));
    let s = enclosing(Lang::Ruby, RUBY, 8, None).unwrap();
    assert_eq!(
        (s.kind, s.name.as_str(), s.start_line, s.end_line),
        (SymbolKind::Method, "build", 7, 9)
    );
    let c = enclosing(Lang::Ruby, RUBY, 4, Some(SymbolKind::Class)).unwrap();
    assert_eq!(
        (c.name.as_str(), c.start_line, c.end_line),
        ("Invoice", 2, 10)
    );
    let module = enclosing(Lang::Ruby, RUBY, 6, None).unwrap();
    assert_eq!(
        module.kind,
        SymbolKind::Class,
        "linea en blanco dentro de la clase"
    );
    assert_eq!(
        enclosing(Lang::Ruby, RUBY, 1, Some(SymbolKind::Method)),
        None
    );
    assert_eq!(enclosing(Lang::Ruby, RUBY, 99, None), None);
    assert_eq!(enclosing(Lang::Ruby, RUBY, 0, None), None);
}

#[test]
fn rust_function_and_impl() {
    let src = "struct A;\n\nimpl A {\n    fn f(&self) -> u32 {\n        1\n    }\n}\n";
    let f = enclosing(Lang::Rust, src, 5, Some(SymbolKind::Method)).unwrap();
    assert_eq!((f.name.as_str(), f.start_line, f.end_line), ("f", 4, 6));
    let i = enclosing(Lang::Rust, src, 5, Some(SymbolKind::Class)).unwrap();
    assert_eq!((i.name.as_str(), i.start_line, i.end_line), ("A", 3, 7));
}

#[test]
fn syntax_errors_do_not_invent_bounds() {
    let broken = "class A\n  def x\n    if (\n  end\n";
    assert_eq!(
        enclosing(Lang::Ruby, broken, 3, Some(SymbolKind::Method)),
        None
    );
    let dangling = "class A\n  def x\n    y = 1 +\n  end\nend\n";
    assert_eq!(
        enclosing(Lang::Ruby, dangling, 3, Some(SymbolKind::Method)),
        None
    );
}

#[test]
fn language_by_path() {
    assert_eq!(Lang::from_path("app/models/user.rb"), Some(Lang::Ruby));
    assert_eq!(Lang::from_path("Gemfile"), Some(Lang::Ruby));
    assert_eq!(Lang::from_path("lib/tasks/x.rake"), Some(Lang::Ruby));
    assert_eq!(Lang::from_path("src/lib.rs"), Some(Lang::Rust));
    assert_eq!(Lang::from_path("web/app.tsx"), None);
    assert_eq!(Lang::from_path("README"), None);
}
