//! リリースノートをまとめる。`cargo xtask release-notes` で実行する。
//!
//! 変更ごとの断片 `release-notes/next/*.md` を節ごとに集めて `release-notes/<版>.md` にし、断片を消す。
//! 版はワークスペースの版（xtask 自身も同じ版）。版のファイルがもうあれば、そのあとに増えた断片を節の末尾に足す。
//! できたファイルは release.yml が GitHub Release の本文にする。書き方は docs/development.md。

use anyhow::{Context, Result, bail, ensure};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

/// 節の見出し。リリースノートに並ぶ順。
const SECTIONS: [&str; 4] = [
    "Upgrading an existing project",
    "Highlights",
    "Fixed",
    "Known limitations",
];

/// 節ごとの本文（[`SECTIONS`] と同じ順。無い節は空）。
type Notes = [String; SECTIONS.len()];

/// 断片を `version` のリリースノートにまとめて断片を消し、書いたファイルと断片の数を返す。
pub fn collect(root: &Path, version: &str) -> Result<(PathBuf, usize)> {
    let dir = root.join("release-notes");
    let next = dir.join("next");
    // 置き場所がリンクなら、リポジトリの外を読み書きしたり消したりしてしまう
    for d in [&dir, &next] {
        ensure!(!d.is_symlink(), "{}: must not be a link", d.display());
    }
    let fragments = fragments(&next)?;
    ensure!(
        !fragments.is_empty(),
        "no fragments in release-notes/next: there is nothing to collect"
    );
    let target = dir.join(format!("{version}.md"));
    let mut notes = if target.exists() {
        parse(&read(&target)?).with_context(|| format!("{}", target.display()))?
    } else {
        Notes::default()
    };
    let mut collected = Vec::new();
    for file in &fragments {
        let text = read(file)?;
        let items = parse(&text).with_context(|| format!("{}", file.display()))?;
        collected.push((file.as_path(), text));
        for (all, new) in notes.iter_mut().zip(items) {
            if new.is_empty() {
                continue;
            }
            ensure!(
                new.starts_with("- "),
                "{}: every section must be a list (`- …`)",
                file.display()
            );
            if !all.is_empty() {
                all.push('\n');
            }
            all.push_str(&new);
        }
    }
    // 別の名前に書いてから置き換える（書き込みが途中で止まっても、今あるノートは残る）
    let new = dir.join(format!("{version}.md.new"));
    write_new(&new, &render(&notes)).with_context(|| format!("cannot write {}", new.display()))?;
    fs::rename(&new, &target).with_context(|| format!("cannot write {}", target.display()))?;
    remove(&collected, &target)?;
    Ok((target, fragments.len()))
}

/// まとめ終えた断片を消す。読んだあとに書き換えられた断片は、新しい中身を失わないように消さない。
/// 残った断片はもうノートに入っているので、そのまま実行し直すと項目が重なる。何をすればよいかをエラーに書く。
fn remove(collected: &[(&Path, String)], target: &Path) -> Result<()> {
    let mut left = Vec::new();
    for (file, text) in collected {
        let result = match read(file) {
            Ok(now) if now != *text => {
                Err("changed after it was read, so the notes only have its old text".to_owned())
            }
            Ok(_) => fs::remove_file(file).map_err(|e| e.to_string()),
            Err(e) => Err(format!("{e:#}")),
        };
        if let Err(reason) = result {
            left.push(format!("- {}: {reason}", file.display()));
        }
    }
    ensure!(
        left.is_empty(),
        "{} is written with the items of these files as they were read, but the files are still there:\n{}\n\
         Do not run the command again yet, or their items will appear twice. Compare each file with the notes, \
         add what is missing by hand, then delete the file.",
        target.display(),
        left.join("\n")
    );
    Ok(())
}

/// 新しいファイルとして書く。前の実行の残りやリンクがあれば、その先に書かずに、それ自体を消す。
fn write_new(file: &Path, text: &str) -> std::io::Result<()> {
    if file.symlink_metadata().is_ok() {
        fs::remove_file(file)?;
    }
    fs::File::create_new(file)?.write_all(text.as_bytes())
}

/// 断片のファイルを名前の順に並べる。ディレクトリが無ければ空（git は空のディレクトリを残さない）。
fn fragments(dir: &Path) -> Result<Vec<PathBuf>> {
    if !dir.exists() {
        return Ok(Vec::new());
    }
    let mut files = Vec::new();
    for entry in fs::read_dir(dir).with_context(|| format!("cannot read {}", dir.display()))? {
        let path = entry?.path();
        if path.extension().is_some_and(|e| e == "md") {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

/// ファイルを読む。リンクは辿らない（リポジトリの外のファイルを、公開するノートに入れない）。
fn read(file: &Path) -> Result<String> {
    let kind =
        fs::symlink_metadata(file).with_context(|| format!("cannot read {}", file.display()))?;
    ensure!(kind.is_file(), "{}: not a regular file", file.display());
    fs::read_to_string(file).with_context(|| format!("cannot read {}", file.display()))
}

/// 本文を節に分ける。知らない見出し、見出しの前の文、中身のない本文は、黙って落とさずエラーにする。
fn parse(text: &str) -> Result<Notes> {
    let mut notes = Notes::default();
    let mut current = None;
    for line in text.lines() {
        if let Some(title) = line.strip_prefix("## ") {
            let title = title.trim();
            let Some(i) = SECTIONS.iter().position(|s| *s == title) else {
                bail!(
                    "unknown section \"{title}\" (use: {})",
                    SECTIONS.join(" / ")
                );
            };
            current = Some(i);
        } else if let Some(i) = current {
            notes[i].push_str(line);
            notes[i].push('\n');
        } else if !line.trim().is_empty() {
            bail!("text before the first `## ` section: {line}");
        }
    }
    for body in &mut notes {
        *body = body.trim().to_owned();
    }
    ensure!(notes.iter().any(|b| !b.is_empty()), "no items");
    Ok(notes)
}

/// 中身のある節だけを、見出しを付けて並べる。
fn render(notes: &Notes) -> String {
    let sections: Vec<String> = SECTIONS
        .iter()
        .zip(notes)
        .filter(|(_, body)| !body.is_empty())
        .map(|(title, body)| format!("## {title}\n\n{body}\n"))
        .collect();
    sections.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 断片を置いた一時ディレクトリ（テストの名前ごと）。
    fn project(name: &str, fragments: &[(&str, &str)]) -> PathBuf {
        let root =
            std::env::temp_dir().join(format!("xtask-release-notes-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        add(&root, fragments);
        root
    }

    fn add(root: &Path, fragments: &[(&str, &str)]) {
        let next = root.join("release-notes/next");
        fs::create_dir_all(&next).unwrap();
        for (file, text) in fragments {
            fs::write(next.join(file), text).unwrap();
        }
    }

    #[test]
    fn fragments_are_grouped_by_section_and_removed() {
        let root = project(
            "group",
            &[
                ("2.md", "## Fixed\n\n- Second (#2)\n"),
                (
                    "1.md",
                    "## Fixed\n- First (#1)\n  continued\n\n## Upgrading an existing project\n\n- Changed (#1)\n",
                ),
            ],
        );
        let (file, count) = collect(&root, "1.2.3").unwrap();
        assert_eq!(count, 2);
        assert_eq!(file, root.join("release-notes/1.2.3.md"));
        assert_eq!(
            fs::read_to_string(&file).unwrap(),
            "## Upgrading an existing project\n\n- Changed (#1)\n\n## Fixed\n\n- First (#1)\n  continued\n- Second (#2)\n"
        );
        assert!(
            fragments(&root.join("release-notes/next"))
                .unwrap()
                .is_empty()
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn later_fragments_are_added_to_the_existing_notes() {
        let root = project("later", &[("3.md", "## Fixed\n\n- Late (#3)\n")]);
        let file = root.join("release-notes/1.2.3.md");
        fs::write(&file, "## Fixed\n\nEdited by hand.\n\n- Early (#1)\n").unwrap();
        collect(&root, "1.2.3").unwrap();
        assert_eq!(
            fs::read_to_string(&file).unwrap(),
            "## Fixed\n\nEdited by hand.\n\n- Early (#1)\n- Late (#3)\n"
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_bad_fragment_stops_before_anything_changes() {
        for (name, text, message) in [
            ("heading", "## Bug fixes\n\n- A\n", "unknown section"),
            ("before", "- A\n", "text before the first"),
            ("empty", "## Fixed\n", "no items"),
            ("prose", "## Fixed\n\nA sentence.\n", "must be a list"),
        ] {
            let root = project(name, &[("1.md", "## Fixed\n\n- Good\n"), ("2.md", text)]);
            let error = format!("{:#}", collect(&root, "1.2.3").unwrap_err());
            assert!(error.contains(message) && error.contains("2.md"), "{error}");
            assert!(!root.join("release-notes/1.2.3.md").exists());
            assert_eq!(
                fragments(&root.join("release-notes/next")).unwrap().len(),
                2
            );
            fs::remove_dir_all(root).unwrap();
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_link_is_not_followed() {
        let root = project("link", &[]);
        let outside = root.join("outside.md");
        fs::write(&outside, "## Fixed\n\n- Outside\n").unwrap();
        std::os::unix::fs::symlink(&outside, root.join("release-notes/next/1.md")).unwrap();
        let error = format!("{:#}", collect(&root, "1.2.3").unwrap_err());
        assert!(error.contains("not a regular file"), "{error}");
        assert!(!root.join("release-notes/1.2.3.md").exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_directory_is_refused() {
        for linked in ["release-notes", "release-notes/next"] {
            let root = project(
                &format!("dir-{}", linked.len()),
                &[("1.md", "## Fixed\n\n- A\n")],
            );
            let outside = root.join("outside");
            fs::rename(root.join(linked), &outside).unwrap();
            std::os::unix::fs::symlink(&outside, root.join(linked)).unwrap();
            let error = format!("{:#}", collect(&root, "1.2.3").unwrap_err());
            assert!(error.contains("must not be a link"), "{error}");
            assert!(root.join("release-notes/next/1.md").exists());
            assert!(!root.join("release-notes/1.2.3.md").exists());
            fs::remove_dir_all(root).unwrap();
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_link_in_place_of_the_temporary_file_is_not_written_through() {
        let root = project("temporary", &[("1.md", "## Fixed\n\n- A\n")]);
        let outside = root.join("outside.md");
        fs::write(&outside, "keep").unwrap();
        std::os::unix::fs::symlink(&outside, root.join("release-notes/1.2.3.md.new")).unwrap();
        let (file, _) = collect(&root, "1.2.3").unwrap();
        assert_eq!(fs::read_to_string(&outside).unwrap(), "keep");
        assert!(!file.is_symlink());
        assert_eq!(fs::read_to_string(&file).unwrap(), "## Fixed\n\n- A\n");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_fragment_that_cannot_be_removed_is_kept_and_explained() {
        let old = "## Fixed\n\n- Old\n";
        let root = project("kept", &[("1.md", "## Fixed\n\n- New\n"), ("2.md", old)]);
        let next = root.join("release-notes/next");
        let target = root.join("release-notes/1.2.3.md");
        let (changed, same, gone) = (next.join("1.md"), next.join("2.md"), next.join("3.md"));
        let collected = [&changed, &same, &gone].map(|f| (f.as_path(), old.to_owned()));
        let error = format!("{:#}", remove(&collected, &target).unwrap_err());
        for part in [
            "1.2.3.md is written",
            "1.md: changed after it was read",
            "3.md: cannot read",
            "Do not run",
        ] {
            assert!(error.contains(part), "{error}");
        }
        assert!(!error.contains("2.md:"), "{error}");
        assert_eq!(fragments(&next).unwrap(), [changed]);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn nothing_to_collect_is_an_error() {
        let root = project("none", &[]);
        assert!(collect(&root, "1.2.3").is_err());
        fs::remove_dir_all(root).unwrap();
    }
}
