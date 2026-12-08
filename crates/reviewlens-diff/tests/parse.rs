use reviewlens_core::{FileStatus, LineKind};
use reviewlens_diff::{diff_hash, parse};

fn lines(text: &str) -> Vec<u8> {
    text.as_bytes().to_vec()
}

#[test]
fn modified_file_with_two_hunks() {
    let diff = lines(
        "diff --git a/src/app.rb b/src/app.rb
index 1111111..2222222 100644
--- a/src/app.rb
+++ b/src/app.rb
@@ -1,3 +1,3 @@ class App
 one
-two
+TWO
 three
@@ -10,2 +10,3 @@ def call
 ten
+ten and a half
 eleven
",
    );
    let files = parse(&diff).unwrap();
    assert_eq!(files.len(), 1);
    let f = &files[0];
    assert_eq!(f.status, FileStatus::Modified);
    assert_eq!(f.old_path.as_deref(), Some("src/app.rb"));
    assert_eq!(f.new_path.as_deref(), Some("src/app.rb"));
    assert_eq!((f.additions, f.deletions), (2, 1));
    assert_eq!(f.hunks.len(), 2);
    assert_eq!(f.hunks[0].section, "class App");

    let h0 = &f.hunks[0].lines;
    assert_eq!(h0[1].kind, LineKind::Delete);
    assert_eq!((h0[1].old_line, h0[1].new_line), (Some(2), None));
    assert_eq!(h0[2].kind, LineKind::Add);
    assert_eq!((h0[2].old_line, h0[2].new_line), (None, Some(2)));
    assert_eq!((h0[3].old_line, h0[3].new_line), (Some(3), Some(3)));

    let h1 = &f.hunks[1].lines;
    assert_eq!((h1[1].old_line, h1[1].new_line), (None, Some(11)));
    assert_eq!((h1[2].old_line, h1[2].new_line), (Some(11), Some(12)));
}

#[test]
fn line_ids_are_deterministic_and_unique() {
    let diff = lines(
        "diff --git a/a.txt b/a.txt
--- a/a.txt
+++ b/a.txt
@@ -1 +1 @@
-x
+y
diff --git a/b.txt b/b.txt
--- a/b.txt
+++ b/b.txt
@@ -1 +1 @@
-x
+y
",
    );
    let first = parse(&diff).unwrap();
    let second = parse(&diff).unwrap();
    assert_eq!(first, second);

    let ids: Vec<&str> = first
        .iter()
        .flat_map(|f| {
            f.hunks
                .iter()
                .flat_map(|h| h.lines.iter().map(|l| l.id.as_str()))
        })
        .collect();
    assert_eq!(ids, ["f0h0l0", "f0h0l1", "f1h0l0", "f1h0l1"]);
}

#[test]
fn added_and_deleted_files() {
    let diff = lines(
        "diff --git a/new.rb b/new.rb
new file mode 100644
index 0000000..1111111
--- /dev/null
+++ b/new.rb
@@ -0,0 +1,2 @@
+a
+b
diff --git a/old.rb b/old.rb
deleted file mode 100644
index 1111111..0000000
--- a/old.rb
+++ /dev/null
@@ -1 +0,0 @@
-gone
",
    );
    let files = parse(&diff).unwrap();
    assert_eq!(files[0].status, FileStatus::Added);
    assert_eq!(files[0].old_path, None);
    assert_eq!(files[0].new_path.as_deref(), Some("new.rb"));
    assert_eq!(files[0].additions, 2);
    assert_eq!(files[1].status, FileStatus::Deleted);
    assert_eq!(files[1].old_path.as_deref(), Some("old.rb"));
    assert_eq!(files[1].new_path, None);
    assert_eq!(files[1].deletions, 1);
}

#[test]
fn empty_new_file_has_no_hunks_but_is_kept() {
    let diff = lines(
        "diff --git a/empty.txt b/empty.txt
new file mode 100644
index 0000000..e69de29
",
    );
    let files = parse(&diff).unwrap();
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].status, FileStatus::Added);
    assert_eq!(files[0].new_path.as_deref(), Some("empty.txt"));
    assert!(files[0].hunks.is_empty());
}

#[test]
fn pure_rename_and_rename_with_changes() {
    let diff = lines(
        "diff --git a/lib/old name.rb b/lib/new name.rb
similarity index 100%
rename from lib/old name.rb
rename to lib/new name.rb
diff --git a/x.rb b/y.rb
similarity index 80%
rename from x.rb
rename to y.rb
index 1111111..2222222 100644
--- a/x.rb
+++ b/y.rb
@@ -1 +1 @@
-old
+new
",
    );
    let files = parse(&diff).unwrap();
    assert_eq!(files[0].status, FileStatus::Renamed);
    assert_eq!(files[0].old_path.as_deref(), Some("lib/old name.rb"));
    assert_eq!(files[0].new_path.as_deref(), Some("lib/new name.rb"));
    assert!(files[0].hunks.is_empty());
    assert_eq!(files[1].status, FileStatus::Renamed);
    assert_eq!(files[1].old_path.as_deref(), Some("x.rb"));
    assert_eq!(files[1].new_path.as_deref(), Some("y.rb"));
    assert_eq!(files[1].hunks.len(), 1);
}

#[test]
fn binary_files_are_reported_not_hidden() {
    let diff = lines(
        "diff --git a/logo.png b/logo.png
index 1111111..2222222 100644
Binary files a/logo.png and b/logo.png differ
diff --git a/icon.png b/icon.png
new file mode 100644
index 0000000..3333333
GIT binary patch
literal 10
RcmZ?wbhPl+\n+\n
literal 0
HcmV?d00001

diff --git a/after.txt b/after.txt
--- a/after.txt
+++ b/after.txt
@@ -1 +1 @@
-a
+b
",
    );
    let files = parse(&diff).unwrap();
    assert_eq!(files.len(), 3);
    assert!(files[0].binary);
    assert_eq!(files[0].new_path.as_deref(), Some("logo.png"));
    assert!(files[1].binary);
    assert_eq!(files[1].status, FileStatus::Added);
    assert!(!files[2].binary);
    assert_eq!(files[2].additions, 1);
}

#[test]
fn mode_change_without_content() {
    let diff = lines(
        "diff --git a/bin/run b/bin/run
old mode 100644
new mode 100755
",
    );
    let files = parse(&diff).unwrap();
    assert_eq!(files[0].status, FileStatus::Modified);
    assert_eq!(files[0].mode_change.as_deref(), Some("100644 -> 100755"));
    assert_eq!(files[0].new_path.as_deref(), Some("bin/run"));
}

#[test]
fn no_newline_marker_is_attached_to_previous_line() {
    let diff = lines(
        "diff --git a/a.txt b/a.txt
--- a/a.txt
+++ b/a.txt
@@ -1 +1 @@
-old
\\ No newline at end of file
+new
\\ No newline at end of file
",
    );
    let files = parse(&diff).unwrap();
    let hunk = &files[0].hunks[0].lines;
    assert_eq!(hunk.len(), 2);
    assert!(hunk[0].no_newline_at_eof);
    assert!(hunk[1].no_newline_at_eof);
}

#[test]
fn content_lines_that_look_like_headers_are_content() {
    let diff = lines(
        "diff --git a/notes.md b/notes.md
--- a/notes.md
+++ b/notes.md
@@ -1,2 +1,3 @@
--- a/fake
+++ b/fake
+diff --git a/x b/x
 tail
",
    );
    let files = parse(&diff).unwrap();
    assert_eq!(files.len(), 1);
    let l = &files[0].hunks[0].lines;
    assert_eq!(l[0].kind, LineKind::Delete);
    assert_eq!(l[0].content, "-- a/fake");
    assert_eq!(l[1].kind, LineKind::Add);
    assert_eq!(l[1].content, "++ b/fake");
    assert_eq!(l[2].kind, LineKind::Add);
    assert_eq!(l[2].content, "diff --git a/x b/x");
}

#[test]
fn quoted_paths_are_unescaped() {
    let diff = lines(
        "diff --git \"a/dir/caf\\303\\251.txt\" \"b/dir/caf\\303\\251.txt\"
--- \"a/dir/caf\\303\\251.txt\"
+++ \"b/dir/caf\\303\\251.txt\"
@@ -1 +1 @@
-a
+b
",
    );
    let files = parse(&diff).unwrap();
    assert_eq!(files[0].new_path.as_deref(), Some("dir/caf\u{e9}.txt"));
}

#[test]
fn crlf_is_preserved_in_content() {
    let diff = b"diff --git a/w.txt b/w.txt\n--- a/w.txt\n+++ b/w.txt\n@@ -1 +1 @@\n-a\r\n+b\r\n";
    let files = parse(diff).unwrap();
    assert_eq!(files[0].hunks[0].lines[1].content, "b\r");
}

#[test]
fn context_line_without_leading_space_is_accepted() {
    let diff = lines(
        "diff --git a/a.txt b/a.txt
--- a/a.txt
+++ b/a.txt
@@ -1,3 +1,3 @@
 a

-c
+C
",
    );
    let files = parse(&diff).unwrap();
    let l = &files[0].hunks[0].lines;
    assert_eq!(l[1].kind, LineKind::Context);
    assert_eq!(l[1].content, "");
}

#[test]
fn truncated_hunk_is_an_error() {
    let diff = lines(
        "diff --git a/a.txt b/a.txt
--- a/a.txt
+++ b/a.txt
@@ -1,3 +1,3 @@
 a
",
    );
    let err = parse(&diff).unwrap_err();
    assert!(err.message.contains("truncado"), "{err}");
}

#[test]
fn invalid_hunk_line_is_an_error() {
    let diff = lines(
        "diff --git a/a.txt b/a.txt
--- a/a.txt
+++ b/a.txt
@@ -1,2 +1,2 @@
 a
?b
",
    );
    assert!(parse(&diff).is_err());
}

#[test]
fn empty_input_has_no_files() {
    assert!(parse(b"").unwrap().is_empty());
}

#[test]
fn hash_is_stable_and_byte_sensitive() {
    assert_eq!(diff_hash(b"abc"), diff_hash(b"abc"));
    assert_ne!(diff_hash(b"abc"), diff_hash(b"abc\r"));
    assert_eq!(diff_hash(b"").len(), 64);
}
