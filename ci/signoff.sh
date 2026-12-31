#!/bin/sh
# Every commit from BASE to HEAD needs the sign-off of its author.
# Usage: signoff.sh BASE [HEAD]
set -eu
base=$1
head=${2:-HEAD}
# A new branch or a rewritten one has no usable base: look at everything.
if git merge-base "$base" "$head" >/dev/null 2>&1; then range=$base..$head; else range=$head base=--root; fi

lower() { tr '[:upper:]' '[:lower:]'; }
missing=0
total=0
for commit in $(git rev-list --no-merges --reverse "$range"); do
    total=$((total + 1))
    signers=$(git show -s --format='%(trailers:key=Signed-off-by,valueonly)' "$commit" | lower)
    author=$(git show -s --format=%ae "$commit" | lower)
    # GitHub may replace the author's address when it squashes a pull request: any sign-off will do.
    if [ -n "$signers" ] && [ "$(git show -s --format=%ce "$commit")" = noreply@github.com ]; then continue; fi
    case $signers in
    *"<$author>"*) ;;
    *)
        missing=$((missing + 1))
        git show -s --format='%h %an: %s' "$commit"
        ;;
    esac
done
if [ "$missing" -gt 0 ]; then
    echo "$missing of $total commits have no sign-off of their author."
    echo "If the work is yours to contribute (https://developercertificate.org), run: git rebase --signoff $base"
    exit 1
fi
echo "Sign-off found in every commit ($total)."
