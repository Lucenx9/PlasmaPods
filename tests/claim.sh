#!/bin/bash
# Exercise competing claims and real Git hooks without GitHub or the user's remote.
set -euo pipefail
export GIT_ALLOW_PROTOCOL=file GIT_CONFIG_GLOBAL=/dev/null GIT_CONFIG_NOSYSTEM=1
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
export FAKE_ORIGIN=$tmp/origin.git
mkdir -p "$tmp/fixture/scripts"
cp -R .githooks "$tmp/fixture/"
cp scripts/{agent,agent-hooks,codescene} "$tmp/fixture/scripts/"
git init -qb main "$tmp/fixture"
git -C "$tmp/fixture" add .
git -C "$tmp/fixture" -c user.email=test@example.org -c user.name=test commit -qm base
git clone -q --bare "$tmp/fixture" "$FAKE_ORIGIN"
mkdir "$tmp/bin"
cat > "$tmp/bin/git" <<'GIT'
#!/bin/bash
if [[ $* == 'remote get-url origin' ]]; then
    echo git@github.com:Lucenx9/PlasmaPods.git
else
    exec /usr/bin/git "$@"
fi
GIT
cat > "$tmp/bin/gh" <<'GH'
#!/bin/bash
set -eu
issue='{"number":37,"state":"open","labels":[{"name":"ready-for-agent"}]}'
case "$2" in
    repos/Lucenx9/PlasmaPods/issues/37) echo "$issue" ;;
    repos/Lucenx9/PlasmaPods/issues\?*) echo "[[$issue]]" ;;
    repos/Lucenx9/PlasmaPods/git/refs)
        [[ $4 == ref=refs/heads/bugfix/issue-37 ]]
        git --git-dir="$FAKE_ORIGIN" update-ref "${4#ref=}" "${6#sha=}" 0000000000000000000000000000000000000000
        echo '{}' ;;
    *) exit 88 ;;
esac
GH
chmod +x "$tmp/bin/"*
export PATH="$tmp/bin:$PATH"
for name in a b; do
    git clone -q "$FAKE_ORIGIN" "$tmp/$name"
    (cd "$tmp/$name" && ./scripts/agent ready | grep -q '#37')
done
declare -A claims
for name in a b; do
    (cd "$tmp/$name" && ./scripts/agent claim 37 > "$tmp/$name.log" 2>&1) &
    claims[$name]=$!
done
winner=
for name in a b; do
    if wait "${claims[$name]}"; then
        test -z "$winner"
        winner=$name
        grep -q 'Claimed #37' "$tmp/$name.log"
    fi
done
test -n "$winner"
test "$(grep -h 'Claimed #37' "$tmp/"?.log | wc -l)" = 1
for name in a b; do
    cd "$tmp/$name"
    ready=$(./scripts/agent ready)
    test -z "$ready"
    if [[ $name != "$winner" ]]; then
        test "$(git branch --show-current)" = main
        continue
    fi
    test "$(git branch --show-current)" = bugfix/issue-37
    mkdir tests
    echo 'print("synthetic regression")' >tests/example.py
    git add tests/example.py
    git -c user.email=test@example.org -c user.name=test commit -qm fixture
    if git push -q origin HEAD 2>"$tmp/error"; then exit 8; fi
    grep -q 'Run ./scripts/agent verify' "$tmp/error"
    git fetch -q origin
    ./scripts/agent policy "$(git rev-parse origin/main)" bugfix/issue-37
    if git push -q origin HEAD:main 2>"$tmp/error"; then exit 9; fi
    grep -q 'only to its matching' "$tmp/error"
done
echo "Only one claim succeeded and both unsafe pushes were blocked"
