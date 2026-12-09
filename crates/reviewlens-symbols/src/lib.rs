//! Limites de metodo y clase con tree-sitter, solo para expandir contexto (R11).
//! Sin indexacion ni navegacion a definiciones. Lenguajes: Ruby y Rust.

use tree_sitter::{Language, Node, Parser};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Ruby,
    Rust,
}

impl Lang {
    /// Lenguaje por ruta; `None` si no esta soportado (se expande por lineas).
    pub fn from_path(path: &str) -> Option<Self> {
        let name = path.rsplit('/').next().unwrap_or(path);
        let ext = name.rsplit_once('.').map(|(_, e)| e);
        match (name, ext) {
            ("Gemfile" | "Rakefile" | "Guardfile", _) => Some(Self::Ruby),
            (_, Some("rb" | "rake" | "gemspec" | "ru" | "jbuilder")) => Some(Self::Ruby),
            (_, Some("rs")) => Some(Self::Rust),
            _ => None,
        }
    }

    fn language(self) -> Language {
        match self {
            Self::Ruby => tree_sitter_ruby::LANGUAGE.into(),
            Self::Rust => tree_sitter_rust::LANGUAGE.into(),
        }
    }

    /// Tipos de nodo que cuentan como simbolo, con su etiqueta.
    fn kind(self, node_kind: &str) -> Option<SymbolKind> {
        match (self, node_kind) {
            (Self::Ruby, "method" | "singleton_method") => Some(SymbolKind::Method),
            (Self::Ruby, "class" | "singleton_class") => Some(SymbolKind::Class),
            (Self::Ruby, "module") => Some(SymbolKind::Module),
            (Self::Rust, "function_item") => Some(SymbolKind::Method),
            (Self::Rust, "impl_item" | "struct_item" | "enum_item" | "trait_item") => {
                Some(SymbolKind::Class)
            }
            (Self::Rust, "mod_item") => Some(SymbolKind::Module),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SymbolKind {
    Method,
    Class,
    Module,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Symbol {
    pub kind: SymbolKind,
    pub name: String,
    /// Lineas 1-based, inclusivas.
    pub start_line: u32,
    pub end_line: u32,
}

/// Simbolo mas interno de `kind` (o de cualquier tipo si es `None`) que contiene `line`.
/// Con cualquier error de sintaxis devuelve `None`: un limite mal recuperado seria inventado,
/// y la interfaz expande por lineas.
pub fn enclosing(lang: Lang, source: &str, line: u32, kind: Option<SymbolKind>) -> Option<Symbol> {
    if line == 0 {
        return None;
    }
    let mut parser = Parser::new();
    parser.set_language(&lang.language()).ok()?;
    let tree = parser.parse(source, None)?;
    if tree.root_node().has_error() {
        return None;
    }
    let row = (line - 1) as usize;
    let mut best: Option<Symbol> = None;
    let mut cursor = tree.root_node().walk();
    let mut node = tree.root_node();
    loop {
        if let Some(k) = lang.kind(node.kind())
            && kind.is_none_or(|want| want == k)
        {
            best = Some(symbol(lang, node, k, source));
        }
        let next = node
            .children(&mut cursor)
            .find(|c| c.start_position().row <= row && row <= c.end_position().row);
        match next {
            Some(child) => node = child,
            None => break,
        }
    }
    best
}

fn symbol(lang: Lang, node: Node, kind: SymbolKind, source: &str) -> Symbol {
    let name = node
        .child_by_field_name("name")
        .or_else(|| match lang {
            Lang::Rust => node.child_by_field_name("type"),
            Lang::Ruby => None,
        })
        .and_then(|n| n.utf8_text(source.as_bytes()).ok())
        .unwrap_or("")
        .to_string();
    Symbol {
        kind,
        name,
        start_line: node.start_position().row as u32 + 1,
        end_line: node.end_position().row as u32 + 1,
    }
}
