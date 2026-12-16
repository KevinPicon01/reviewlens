//! Contrato E5 hilos, caso 2: agrupacion determinista.

use reviewlens_core::{RemoteComment, Side, group_threads};

fn c(id: u64, reply_to: Option<u64>, path: &str, line: Option<u32>, at: &str) -> RemoteComment {
    RemoteComment {
        id,
        in_reply_to: reply_to,
        author: "ana".into(),
        body: format!("c{id}"),
        path: path.into(),
        side: line.map(|_| Side::Right),
        line,
        start_line: None,
        created_at: at.into(),
        html_url: None,
    }
}

type Row<'a> = (u64, &'a str, Option<u32>, bool, Vec<u64>);

#[test]
fn groups_replies_under_roots_in_order() {
    let comments = vec![
        c(5, Some(1), "b.rs", Some(3), "2026-12-05T00:00:00Z"),
        c(1, None, "b.rs", Some(3), "2026-12-01T00:00:00Z"),
        c(4, Some(1), "b.rs", Some(3), "2026-12-02T00:00:00Z"),
        c(2, None, "a.rs", Some(20), "2026-12-01T00:00:00Z"),
        c(3, None, "a.rs", None, "2026-11-01T00:00:00Z"),
        c(9, Some(77), "a.rs", Some(5), "2026-12-01T00:00:00Z"),
    ];
    let threads = group_threads(comments);
    let summary: Vec<Row> = threads
        .iter()
        .map(|t| {
            (
                t.root_id,
                t.path.as_str(),
                t.line,
                t.outdated,
                t.comments.iter().map(|c| c.id).collect(),
            )
        })
        .collect();
    assert_eq!(
        summary,
        vec![
            (9, "a.rs", Some(5), false, vec![9]),
            (2, "a.rs", Some(20), false, vec![2]),
            (1, "b.rs", Some(3), false, vec![1, 4, 5]),
            (3, "a.rs", None, true, vec![3]),
        ]
    );
}

fn st(root: u64, resolved: bool) -> reviewlens_core::ThreadState {
    reviewlens_core::ThreadState {
        node_id: format!("PRRT_{root}"),
        root_id: root,
        resolved,
        resolved_by: resolved.then(|| "ana".to_string()),
        can_resolve: !resolved,
        can_unresolve: resolved,
    }
}

/// Caso 7: estados enlazados por raiz y orden no resueltos, obsoletos, resueltos.
#[test]
fn applies_states_and_orders_resolved_last() {
    let comments = vec![
        c(1, None, "a.rs", Some(1), "2026-12-01T00:00:00Z"),
        c(2, None, "b.rs", Some(1), "2026-12-01T00:00:00Z"),
        c(3, None, "a.rs", None, "2026-12-01T00:00:00Z"),
        c(4, None, "c.rs", Some(9), "2026-12-01T00:00:00Z"),
        c(5, None, "a.rs", Some(7), "2026-12-01T00:00:00Z"),
    ];
    let states = vec![
        st(1, true),
        st(2, false),
        st(3, false),
        st(4, true),
        st(99, false),
    ];
    let threads = reviewlens_core::apply_thread_states(group_threads(comments), &states);
    let order: Vec<u64> = threads.iter().map(|t| t.root_id).collect();
    assert_eq!(order, vec![5, 2, 3, 1, 4]);

    let one = threads.iter().find(|t| t.root_id == 1).unwrap();
    assert!(one.resolved);
    assert_eq!(one.node_id.as_deref(), Some("PRRT_1"));
    assert_eq!(one.resolved_by.as_deref(), Some("ana"));
    assert!(one.can_unresolve && !one.can_resolve);

    let without = threads.iter().find(|t| t.root_id == 5).unwrap();
    assert!(!without.resolved);
    assert_eq!(without.node_id, None);
    assert!(!without.can_resolve && !without.can_unresolve);
}
