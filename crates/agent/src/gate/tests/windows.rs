//! The rules of Windows, checked on any system.

use super::*;

const MAIN: &str = r"C:\Users\Ana Júlia\loja";
const WORKTREE: &str = r"C:\Users\Ana Júlia\AppData\Local\overworld\t1";

fn windows() -> Machine {
    Machine::pretend(
        System::Windows,
        r"C:\Users\Ana Júlia",
        &[r"C:\Users\Ana Júlia\AppData\Local\Temp"],
    )
}

fn scope(worktree: bool) -> Scope {
    Scope {
        main_dir: MAIN.into(),
        worktree: worktree.then(|| WORKTREE.into()),
    }
}

fn run(tool: &str, command: &str, scope: &Scope) -> Decision {
    let cwd = scope.worktree.as_ref().unwrap_or(&scope.main_dir);
    let input = call(tool, json!({ "command": command }), &cwd.to_string_lossy());
    decide_on(&windows(), &input, scope)
}

#[test]
fn paths_in_every_spelling() {
    let rows = [
        (r"C:\Users\Ana Júlia\AppData\Local\overworld\t1\a.rs", Allow),
        (r"c:\users\ana júlia\appdata\local\OVERWORLD\T1\a.rs", Allow),
        ("C:/Users/Ana Júlia/AppData/Local/overworld/t1/a.rs", Allow),
        (
            r"\\?\C:\Users\Ana Júlia\AppData\Local\overworld\t1\a.rs",
            Allow,
        ),
        ("/c/Users/Ana Júlia/AppData/Local/overworld/t1/a.rs", Allow),
        (r"src\a.rs", Allow),
        (r"..\t1\src\a.rs", Allow),
        (r"\Users\Ana Júlia\loja\a.rs", Deny),
        (r"C:\USERS\ANA JÚLIA\LOJA\a.rs", Deny),
        (r"\\?\c:\Users\Ana Júlia\loja\a.rs", Deny),
        ("/C/Users/Ana Júlia/loja/a.rs", Deny),
        (r"~\loja\a.rs", Deny),
        (r"%USERPROFILE%\loja\a.rs", Deny),
        (r"D:\Users\Ana Júlia\loja\a.rs", Ask),
        (r"\\servidor\c$\a.rs", Ask),
        (r"C:\Users\Ana Júlia\loja2\a.rs", Ask),
        (r"C:\Users\Ana Júlia\AppData\Local\Temp\a.rs", Allow),
        (r"C:\Users\Ana Júlia\loja\.GIT\config", Ask),
    ];
    table(rows, |path| {
        let input = call("Edit", json!({ "file_path": path }), WORKTREE);
        decide_on(&windows(), &input, &scope(true))
    });
    let input = call(
        "Edit",
        json!({ "file_path": format!(r"{MAIN}\src\a.rs") }),
        WORKTREE,
    );
    let refused = reason(decide_on(&windows(), &input, &scope(true)));
    assert!(
        refused.contains(&format!(r"{WORKTREE}\src\a.rs")),
        "{refused}"
    );
}

#[test]
fn git_bash() {
    let rows = [
        ("ls && git.exe status 2>/dev/null", Allow),
        ("cat a > NUL", Allow),
        ("echo x > /tmp/a", Allow),
        ("rm \"/c/Users/Ana Júlia/loja/a\"", Deny),
        (r#"rm "C:\Users\Ana Júlia\loja\a""#, Deny),
        ("cd ~/loja && npm install", Deny),
        ("git.exe worktree add ../y", Deny),
        ("cmd //c \"del /q C:\\Users\\x\\a\"", Ask),
        ("powershell -NoProfile -Command \"git push\"", Ask),
    ];
    table(rows, |command| run("Bash", command, &scope(true)));
}

#[test]
fn powershell_reads_without_a_worktree() {
    let rows = [
        (
            "Get-ChildItem -Recurse -Filter *.rs | Select-Object -First 5",
            Allow,
        ),
        (
            "Get-Content src\\a.rs | Where-Object { $_ -match 'fn' } | ForEach-Object { $_.Trim() }",
            Allow,
        ),
        ("git status; git log -5", Allow),
        ("$x = Get-Content a.txt; Write-Output \"$x\"", Allow),
        ("(Get-Content a.txt).Count", Allow),
        ("Test-Path a.txt 2>$null", Allow),
        (
            "if (Test-Path a.txt) { Get-Content a.txt } else { 'não' }",
            Allow,
        ),
        ("Set-Location src; ls", Allow),
        ("Remove-Item a.txt", Move),
        ("Get-Content a.txt | Set-Content b.txt", Move),
        ("'x' > a.txt", Move),
        ("Get-ChildItem | ForEach-Object { Remove-Item $_ }", Move),
        ("npm install", Move),
        ("git worktree add ..\\y", Deny),
        ("[IO.File]::WriteAllText('a', 'b')", Move),
    ];
    table(rows, |command| run("PowerShell", command, &scope(false)));
}

#[test]
fn powershell_with_a_worktree() {
    let rows = [
        ("npm install; Remove-Item -Recurse -Force dist", Allow),
        ("New-Item -ItemType Directory -Path src\\novo", Allow),
        ("Get-Content ~\\loja\\a.txt", Allow),
        ("Copy-Item ~\\loja\\.env .", Allow),
        ("Remove-Item ~\\loja\\a.txt, b.txt", Deny),
        ("Remove-Item -Path b.txt,~\\loja\\a.txt", Deny),
        ("del \"$env:USERPROFILE\\loja\\a.txt\"", Deny),
        ("Copy-Item a -Destination ~\\loja", Deny),
        ("Copy-Item a ~\\loja", Deny),
        ("cd ~\\loja; npm install", Deny),
        ("Set-Location -Path ~\\loja; npm install", Deny),
        ("'x' | Out-File ~\\loja\\a", Deny),
        ("Set-Content -Value ~\\loja\\a -Path b", Allow),
        ("Remove-Item D:\\x", Ask),
        ("& 'C:\\Program Files\\Git\\cmd\\git.exe' push", Ask),
        ("git push", Ask),
        ("git commit -m @'\nfeat: it's done\n'@", Allow),
    ];
    table(rows, |command| run("PowerShell", command, &scope(true)));
}
