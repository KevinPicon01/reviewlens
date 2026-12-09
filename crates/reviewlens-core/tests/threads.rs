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
