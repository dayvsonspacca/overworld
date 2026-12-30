use super::*;

#[test]
fn reading_needs_no_worktree() {
    in_main([
        ("ls -la", Allow),
        ("cat src/a.rs | grep -n 'fn main' | head -20", Allow),
        ("cd src && rg --files | wc -l", Allow),
        ("find . -name '*.rs' -not -path './target/*'", Allow),
        ("find . -name '*.rs' -exec grep -l foo {} +", Allow),
        ("find . -name '*.rs' | xargs -n 1 wc -l", Allow),
        ("ls nada 2>/dev/null || echo 'não tem'", Allow),
        ("ls nada > /dev/null 2>&1; echo $?", Allow),
        ("ls &>/dev/null", Allow),
        ("pwd; which cargo\ntail -n 5 a.txt", Allow),
        ("sort a.txt | uniq -c", Allow),
        ("sed -n '1,20p' a.txt", Allow),
        ("awk '$3 > 5 { print $1 }' a.txt", Allow),
        ("for f in *.rs; do echo \"$f\"; wc -l < \"$f\"; done", Allow),
        ("if [ -f a ]; then cat a; else echo não; fi", Allow),
        ("[[ -f a && 2 > 1 ]] && cat a", Allow),
        ("X=src; ls $X # comentário > a", Allow),
        ("echo \"$(cat a.txt)\" `pwd`", Allow),
        ("diff <(ls a) <(ls b)", Allow),
        ("cat <<'EOF'\nit's > a; rm b\nEOF", Allow),
        ("cargo --version && node -v", Allow),
        ("timeout 5 cat a", Allow),
        ("bash -c 'ls | head'", Allow),
        ("curl -s https://example.com | jq .", Allow),
        ("npm ls", Allow),
        (
            "curl -s -o /dev/null -w '%{http_code}' localhost:3000",
            Allow,
        ),
        ("wget -qO- https://example.com", Allow),
        ("gzip -dc a.gz | head", Allow),
        ("ls | tee /dev/stderr | wc -l", Allow),
        ("echo $((1 + 2))", Allow),
        ("", Allow),
    ]);
}

#[test]
fn anything_else_needs_a_worktree() {
    in_main([
        ("echo x > a.txt", Move),
        ("ls | tee a.txt", Move),
        ("ls >> /tmp/a", Move),
        ("sed -i 's/a/b/' a.txt", Move),
        ("sed -Ei.bak 's/a/b/' a.txt", Move),
        ("find . -name '*.tmp' -delete", Move),
        ("find . -name '*.tmp' -exec rm {} \\;", Move),
        ("find . | xargs rm", Move),
        ("sort -o a.txt a.txt", Move),
        ("awk '{ print > \"b.txt\" }' a.txt", Move),
        ("cat a.txt && rm a.txt", Move),
        ("echo \"$(rm a.txt)\"", Move),
        ("(cd src; touch b)", Move),
        ("bash -c 'touch a'", Move),
        ("bash <<EOF\ntouch a\nEOF", Move),
        ("npm install", Move),
        ("cargo test", Move),
        ("python -c 'print(1)'", Move),
        ("./script.sh", Move),
        ("$COMANDO", Move),
        ("curl -o a https://example.com", Move),
        ("pytest -v", Move),
        ("curl -sSLo a.txt https://example.com", Move),
        ("xz -d a.xz", Move),
        ("rm $DESCONHECIDA", Move),
        ("echo 'aspas abertas", Move),
    ]);
}

#[test]
fn the_worktree_is_free() {
    in_worktree([
        ("cargo test", Allow),
        ("npm install && npm run build", Allow),
        ("rm -rf target/debug", Allow),
        ("echo x > a.txt", Allow),
        ("mkdir -p src/novo && touch src/novo/mod.rs", Allow),
        ("cd crates/app && rm ../../a.txt", Allow),
        ("echo x > /tmp/a && rm /tmp/a", Allow),
        ("cd /tmp && mkdir x", Allow),
        ("sudo -u ana make", Allow),
        ("DIR=src; rm $DIR/a.rs", Allow),
        ("rm $DESCONHECIDA/a.rs", Allow),
        ("chmod +x scripts/a.sh", Allow),
        ("python3 - <<'EOF'\nopen('a', 'w')\nEOF", Allow),
        ("cargo test 2>&1 | tee /tmp/saida.log | tail -5", Allow),
        ("export PATH=\"$PATH:/opt/x\" && cargo test", Allow),
        ("scp servidor:/tmp/a .", Allow),
        ("find . -name __pycache__ -exec rm -rf {} +", Allow),
        ("find . -name '*.pyc' | xargs rm", Allow),
        ("find ./ -name '*.pyc' -print0 | xargs -0 rm -f", Allow),
        (
            "curl -s -o /dev/null -w '%{http_code}' localhost:3000",
            Allow,
        ),
        ("ls ~/loja && ls | xargs rm", Allow),
        ("rustc -C opt-level=3 a.rs", Allow),
        ("echo ${X:-1} 'aspas abertas", Allow),
    ]);
}

#[test]
fn the_main_folder_is_only_read() {
    in_worktree([
        ("cat /home/ana/loja/README.md", Allow),
        ("cd /home/ana/loja && ls && git log", Allow),
        ("cp /home/ana/loja/.env .", Allow),
        ("diff -r /home/ana/loja/src src", Allow),
        ("(cd /home/ana/loja && ls); npm install", Allow),
        ("cd ~/loja && cd - && npm install", Allow),
        ("cd /home/ana/loja && npm install", Deny),
        ("cd ~/loja/web; npm install", Deny),
        ("cd ~/loja || exit 1\nnpm install", Deny),
        ("npm --prefix /home/ana/loja install", Deny),
        ("make -C /home/ana/loja", Deny),
        (
            "cargo build --manifest-path=/home/ana/loja/Cargo.toml",
            Deny,
        ),
        ("rm /home/ana/loja/x", Deny),
        ("rm -- \"$HOME/loja/x\"", Deny),
        ("rm /home/ana/loja/$ARQUIVO", Deny),
        ("rm -rf /home/ana", Deny),
        ("DIR=/home/ana/loja; rm $DIR/a.rs", Deny),
        ("echo x > /home/ana/loja/x", Deny),
        ("ls &> /home/ana/loja/x", Deny),
        ("echo x | sudo tee -a /home/ana/loja/x", Deny),
        ("cp a /home/ana/loja/", Deny),
        ("cp -t /home/ana/loja a b", Deny),
        ("mv /home/ana/loja/a .", Deny),
        ("sed -i s/a/b/ /home/ana/loja/a", Deny),
        ("find /home/ana/loja -name x -delete", Deny),
        ("find /home/ana/loja -exec rm {} +", Deny),
        ("find /home/ana/loja -exec cat {} +", Allow),
        ("env A=1 B=2 nohup rm /home/ana/loja/x &", Deny),
        ("time timeout -k 1 5 rm /home/ana/loja/x", Deny),
        ("bash -lc 'cd /home/ana/loja && touch a'", Deny),
        ("eval \"rm /home/ana/loja/x\"", Deny),
        ("if true; then rm /home/ana/loja/x; fi", Deny),
        ("{ cd /home/ana/loja; }; touch a", Deny),
        ("limpar() { rm /home/ana/loja/x; }; limpar", Deny),
        ("tar -xzf a.tgz -C /home/ana/loja", Deny),
        ("dd if=a of=/home/ana/loja/x", Deny),
        ("ln -s \"$PWD/a\" /home/ana/loja/a", Deny),
        ("cd ~/loja && ln -s /tmp/a", Deny),
        ("chmod -x /home/ana/loja/a", Deny),
        ("find ~/loja -name '*.tmp' | xargs rm -f", Deny),
        ("ls ~/loja/src | grep a | xargs -I{} rm ~/loja/{}", Deny),
        ("cat lista | xargs -I{} cp {} ~/loja", Deny),
        ("find ~/loja -name '*.tmp' | xargs cat", Allow),
        ("curl -sSLo /home/ana/loja/a https://x", Deny),
        ("cd ~/loja && curl -fsSLO https://x/a", Deny),
        ("wget -qO /home/ana/loja/a https://x", Deny),
        ("cp -rt /home/ana/loja a", Deny),
        ("unzip -qd /home/ana/loja a.zip", Deny),
        ("export DIR=/home/ana/loja; rm -rf $DIR/src", Deny),
        ("DIR=src; export DIR=/home/ana/loja; rm $DIR/a", Deny),
        ("rsync -P a.tgz /home/ana/loja/", Deny),
        ("gzip -d /home/ana/loja/a.gz", Deny),
        ("xz -kr /home/ana/loja/a", Deny),
        ("shred -n 3 /home/ana/loja/a", Deny),
        ("chmod 755 /home/ana/loja/a", Deny),
        ("rsync -at src /home/ana/loja", Deny),
        ("tar czf /home/ana/loja/a.tgz src", Deny),
        ("tar -C /home/ana/loja -czf /tmp/a.tgz .", Allow),
    ]);
}

#[test]
fn changes_outside_the_project_are_asked() {
    in_worktree([
        ("rm ~/outra/x", Ask),
        ("mv a ~/", Ask),
        ("cp a /etc/hosts", Ask),
        ("echo x >> ~/.bashrc", Ask),
        ("cd ~/outra && npm install", Ask),
        ("cd ~/outra && cat a", Allow),
        ("cp ~/outra/a .", Allow),
        ("rm .git/index.lock", Ask),
        ("scp a servidor:/tmp", Ask),
        ("scp -P 22 a servidor:/tmp", Ask),
        ("rsync -P a.tgz servidor:/srv", Ask),
    ]);
}

#[test]
fn the_folder_of_the_worktree_stays() {
    in_worktree([
        (&format!("rm -rf {WORKTREE}") as &str, Deny),
        (&format!("mv {WORKTREE} /tmp/x"), Deny),
        (&format!("cd / && rm -rf {WORKTREE}/target"), Allow),
    ]);
}

#[test]
fn a_refused_command_says_where_to_run_it() {
    let refused = reason(bash("cd ~/loja && npm install", &with_worktree()));
    assert!(refused.contains(WORKTREE), "{refused}");
    let refused = reason(bash("rm ~/loja/src/a.rs", &with_worktree()));
    assert!(
        refused.contains(&format!("{WORKTREE}/src/a.rs")),
        "{refused}"
    );
}

#[test]
fn deep_nesting_does_not_break_it() {
    for (open, close) in [("$(", ")"), ("(", ")"), ("\"$(", ")\"")] {
        let command = format!("{}ls{}", open.repeat(20_000), close.repeat(20_000));
        assert_eq!(answer(&bash(&command, &without_worktree())), Move);
    }
}

#[test]
fn the_script_of_a_skill_runs_as_any_other() {
    let run = |command: &str, scope: &Scope, cwd: &str| {
        let command = command.replace("SKILL", &format!("{SKILLS}/skills/pdf"));
        answer(&decide_on(&linux(), &call("Bash", json!({ "command": command }), cwd), scope))
    };
    for (command, with, without) in [
        ("cd SKILL && sh scripts/run.sh", Allow, Move),
        ("sh SKILL/scripts/run.sh", Allow, Move),
        ("cat SKILL/SKILL.md", Allow, Allow),
        ("echo x > SKILL/SKILL.md", Ask, Move),
        ("cd SKILL && rm -r scripts", Ask, Move),
        ("cd SKILL/../../../../t2/skill && sh run.sh", Ask, Move),
    ] {
        assert_eq!(run(command, &with_worktree(), WORKTREE), with, "{command}");
        assert_eq!(run(command, &without_worktree(), MAIN), without, "{command}");
    }
}
