mod common;

use std::fs;

use common::{Sandbox, commit, git, try_git, write};
use overworld_core::model::FileDiff;
use overworld_git::{diff, list_files, read_file};

fn summary(files: &[FileDiff]) -> Vec<(&str, usize, usize)> {
    files
        .iter()
        .map(|f| (f.path.as_str(), f.added, f.removed))
        .collect()
}

fn find<'a>(files: &'a [FileDiff], path: &str) -> &'a FileDiff {
    files.iter().find(|file| file.path == path).unwrap()
}

#[test]
fn diff_gathers_every_kind_of_change() {
    let sandbox = Sandbox::new();
    let main = sandbox.main();
    commit(&main, "apagado.txt", "a\nb\n");
    commit(&main, "igual.txt", "igual\n");
    commit(&main, "movido.txt", "mesmo\n");
    write(&main, ".gitignore", "alvo\n");
    let base = commit(&main, "fora do index.txt", "1\n2\n");

    commit(&main, "commitado ção.txt", "x\ny\n");
    write(&main, "staged.txt", "s\n");
    git(&main, &["add", "staged.txt"]);
    write(&main, "leia.txt", "um\nDOIS\ntrês\nquatro\n");
    fs::remove_file(main.join("apagado.txt")).unwrap();
    fs::rename(main.join("movido.txt"), main.join("movido 2.txt")).unwrap();
    write(&main, "nova pasta/sem quebra.txt", "1\n2");
    write(&main, "vazio", "");
    write(&main, ".env", "SEGREDO=1");
    write(&main, "nova pasta/.env", "SEGREDO=1");
    write(&main, "alvo/ignorado", "x");
    git(&main, &["rm", "-q", "--cached", "fora do index.txt"]);
    let index = fs::read(main.join(".git/index")).unwrap();

    let files = diff(&main, &base).unwrap();
    assert_eq!(
        summary(&files),
        [
            ("apagado.txt", 0, 2),
            ("commitado ção.txt", 2, 0),
            ("fora do index.txt", 2, 2),
            ("leia.txt", 2, 1),
            ("movido 2.txt", 1, 0),
            ("movido.txt", 0, 1),
            ("nova pasta/sem quebra.txt", 2, 0),
            ("staged.txt", 1, 0),
            ("vazio", 0, 0),
        ]
    );
    let changed = find(&files, "leia.txt");
    assert_eq!(changed.before, "um\ndois\ntrês\n");
    assert_eq!(changed.after, "um\nDOIS\ntrês\nquatro\n");
    assert_eq!(find(&files, "staged.txt").before, "");
    assert_eq!(find(&files, "apagado.txt").before, "a\nb\n");
    assert_eq!(find(&files, "apagado.txt").after, "");
    assert_eq!(find(&files, "fora do index.txt").after, "1\n2\n");
    assert_eq!(fs::read(main.join(".git/index")).unwrap(), index);
    assert!(diff(&main, "nada").is_err());
}

#[test]
fn diff_replaces_what_cannot_be_shown() {
    let sandbox = Sandbox::new();
    let main = sandbox.main();
    write(&main, "cresce.txt", "pouco\n");
    write(&main, "gigante.txt", "linha\n".repeat(200_000));
    let base = commit(&main, "imagem.png", "\0antes");
    write(&main, "imagem.png", "\0depois!");
    write(&main, "nova.png", "\0nova");
    write(&main, "cresce.txt", "linha\n".repeat(200_000));
    write(&main, "gigante.txt", "linha\n");
    write(&main, "novo gigante.txt", "linha\n".repeat(200_000));

    let files = diff(&main, &base).unwrap();
    let image = find(&files, "imagem.png");
    assert_eq!(image.before, "(binary file, 6 bytes)");
    assert_eq!(image.after, "(binary file, 8 bytes)");
    assert_eq!((image.added, image.removed), (0, 0));
    assert_eq!(find(&files, "nova.png").before, "");
    assert_eq!(find(&files, "nova.png").added, 0);
    let grown = find(&files, "cresce.txt");
    assert_eq!(grown.before, "(text file, 6 bytes)");
    assert_eq!(grown.after, "(file too large to show, 1.1 MB)");
    assert!(find(&files, "gigante.txt").before.contains("too large"));
    assert_eq!(find(&files, "novo gigante.txt").added, 200_000);
}

#[test]
fn diff_handles_same_content_in_two_files_and_conflicts() {
    let sandbox = Sandbox::new();
    let main = sandbox.main();
    write(&main, "a", "igual\n");
    let base = commit(&main, "b", "igual\n");
    git(&main, &["switch", "-qc", "x"]);
    write(&main, "novo", "do x\n");
    commit(&main, "a", "do x\n");
    git(&main, &["switch", "-q", "main"]);
    write(&main, "novo", "da main\n");
    write(&main, "b", "da main\n");
    commit(&main, "a", "da main\n");
    assert!(!try_git(&main, &["merge", "x"]).status.success());

    let files = diff(&main, &base).unwrap();
    assert_eq!(find(&files, "a").before, "igual\n");
    assert_eq!(find(&files, "b").before, "igual\n");
    assert!(find(&files, "a").after.contains("<<<<<<<"));
    let new = find(&files, "novo");
    assert!(new.before.is_empty() && new.after.contains(">>>>>>>"));
    assert_eq!(files.len(), 3);
}

#[test]
fn diff_ignores_line_endings_that_git_converts() {
    let sandbox = Sandbox::new();
    let main = sandbox.main();
    git(&main, &["config", "core.autocrlf", "true"]);
    write(&main, "leia.txt", "um\r\nDOIS\r\ntrês\r\n");
    let files = diff(&main, "HEAD").unwrap();
    assert_eq!(summary(&files), [("leia.txt", 1, 1)]);
    assert_eq!(files[0].after, "um\nDOIS\ntrês\n");

    // The same when the repository asks for it, whatever the settings.
    git(&main, &["config", "core.autocrlf", "false"]);
    write(&main, ".gitattributes", "*.txt text eol=crlf\n");
    let files = diff(&main, "HEAD").unwrap();
    assert_eq!(find(&files, "leia.txt").after, "um\nDOIS\ntrês\n");

    // Without conversion every line did change, and that must be visible.
    fs::remove_file(main.join(".gitattributes")).unwrap();
    let files = diff(&main, "HEAD").unwrap();
    assert_eq!(summary(&files), [("leia.txt", 3, 3)]);
    assert_eq!(files[0].after, "um\r\nDOIS\r\ntrês\r\n");
}

#[cfg(unix)]
#[test]
fn diff_shows_links_and_inner_repositories_without_following() {
    let sandbox = Sandbox::new();
    let main = sandbox.main();
    write(&sandbox.path("fora"), "segredo", "segredo");
    std::os::unix::fs::symlink("../fora/segredo", main.join("link")).unwrap();
    git(&main, &["init", "-q", "dentro"]);
    common::configure(&main.join("dentro"));
    commit(&main.join("dentro"), "x", "x");
    let files = diff(&main, "HEAD").unwrap();
    assert_eq!(find(&files, "link").after, "../fora/segredo");
    assert!(
        find(&files, "dentro")
            .after
            .contains("another Git repository")
    );
}

#[test]
fn lists_files_as_a_tree() {
    let sandbox = Sandbox::new();
    let main = sandbox.main();
    write(&main, ".gitignore", "alvo/\n");
    write(&main, "src/z.rs", "");
    write(&main, "src/a b/ç.rs", "");
    write(&main, "src/apagado.rs", "");
    write(&main, "só apagado/x", "");
    commit(&main, "Zeta.txt", "");
    fs::remove_file(main.join("src/apagado.rs")).unwrap();
    fs::remove_dir_all(main.join("só apagado")).unwrap();
    write(&main, "docs/novo.md", "");
    write(&main, "alvo/x", "");

    let entries = list_files(&main).unwrap();
    let found: Vec<_> = entries
        .iter()
        .map(|e| (e.path.as_str(), e.is_dir))
        .collect();
    assert_eq!(
        found,
        [
            ("docs", true),
            ("docs/novo.md", false),
            ("src", true),
            ("src/a b", true),
            ("src/a b/ç.rs", false),
            ("src/z.rs", false),
            (".gitignore", false),
            ("leia.txt", false),
            ("Zeta.txt", false),
        ]
    );
}

#[test]
fn reads_only_text_inside_the_folder() {
    let sandbox = Sandbox::new();
    let main = sandbox.main();
    write(&sandbox.path("fora"), "segredo", "segredo");
    write(&main, "pasta/a ç.txt", "olá");
    write(&main, "binário", "a\0b");
    write(&main, "grande", "x".repeat(2 * 1024 * 1024 + 1));
    let error = |path: &str| read_file(&main, path).unwrap_err().to_string();

    assert_eq!(read_file(&main, "pasta/a ç.txt").unwrap(), "olá");
    assert!(error("../fora/segredo").contains("outside the project folder"));
    assert!(error("pasta/../../fora/segredo").contains("outside the project folder"));
    let absolute = sandbox.path("fora/segredo");
    assert!(error(absolute.to_str().unwrap()).contains("outside the project folder"));
    assert!(error("nada").contains("does not exist"));
    assert!(error("pasta").contains("is not a file"));
    assert!(error("binário").contains("is a binary file"));
    assert!(error("grande").contains("2 MB"));

    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        symlink(&absolute, main.join("link")).unwrap();
        symlink(sandbox.path("fora"), main.join("pasta/link")).unwrap();
        symlink("pasta/a ç.txt", main.join("bom")).unwrap();
        assert!(error("link").contains("outside the project folder"));
        assert!(error("pasta/link/segredo").contains("outside the project folder"));
        assert_eq!(read_file(&main, "bom").unwrap(), "olá");
    }
}
