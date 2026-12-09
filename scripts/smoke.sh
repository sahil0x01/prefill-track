#!/usr/bin/env bash
# End-to-end smoke test for a running prefill instance.
# Usage: BASE_URL=http://localhost:3000 scripts/smoke.sh
set -u

BASE=${BASE_URL:-http://localhost:3000}
BASE=${BASE%/}
JAR=$(mktemp)
OUT=$(mktemp)
trap 'rm -f "$JAR" "$OUT"' EXIT
EMAIL="smoke-$(date +%s)-$$@example.com"
PASS=correct-horse-battery
FAIL=0

pass() { echo "ok   $*"; }
fail() { echo "FAIL $*"; FAIL=$((FAIL + 1)); }
idof() { echo "$1" | sed 's/[?#].*//' | sed 's#.*/##'; }

req() { # method path data expected_status [text]
  local method=$1 path=$2 data=$3 expected=$4 text=${5:-} code
  if [ "$method" = GET ]; then
    code=$(curl -sS -b "$JAR" -c "$JAR" -o "$OUT" -w '%{http_code}' "$BASE$path")
  else
    code=$(curl -sS -b "$JAR" -c "$JAR" -X "$method" --data-binary "$data" -o "$OUT" -w '%{http_code}' "$BASE$path")
  fi
  if [ "$code" != "$expected" ]; then
    fail "$method $path -> $code (wanted $expected)"
    head -c 300 "$OUT"
    echo
    return
  fi
  if [ -n "$text" ] && ! grep -qF -- "$text" "$OUT"; then
    fail "$method $path missing text: $text"
    return
  fi
  pass "$method $path $code"
}

loc() { # method path data -> Location
  curl -sS -b "$JAR" -c "$JAR" -X "$1" --data-binary "$3" -D - -o /dev/null "$BASE$2" \
    | awk 'tolower($1)=="location:"{print $2}' | tr -d '\r'
}

json() { # method path body expected_status [text]
  local code
  code=$(curl -sS -b "$JAR" -X "$1" -H 'Content-Type: application/json' --data-binary "$3" \
    -o "$OUT" -w '%{http_code}' "$BASE$2")
  if [ "$code" != "$4" ]; then
    fail "$1 $2 -> $code (wanted $4)"
    head -c 300 "$OUT"
    echo
    return
  fi
  if [ -n "${5:-}" ] && ! grep -qF -- "$5" "$OUT"; then
    fail "$1 $2 missing text: $5"
    return
  fi
  pass "$1 $2 $code"
}

echo "prefill smoke test against $BASE"

# Anonymous visitors are sent to sign in.
code=$(curl -sS -o /dev/null -w '%{http_code}' "$BASE/")
[ "$code" = 303 ] && pass "anonymous / redirects" || fail "anonymous / -> $code"

req GET /login "" 200 "Sign in to prefill"
req POST /signup "email=$EMAIL&password=$PASS" 303
req GET / "" 200 "Today"
req GET /home "" 200 "Home"
req POST /tasks "title=Smoke+task&priority=1&is_focus=true" 303
req POST /tasks "title=Second+task&priority=2" 303
req GET /tasks "" 200 "Smoke task"
TASK=$(curl -sS -b "$JAR" "$BASE/tasks" | grep -o '/tasks/[0-9a-f-]*/toggle' | head -1 | cut -d/ -f3)
if [ -n "$TASK" ]; then
  json POST "/api/tasks/$TASK/subtasks" '{"title":"Smoke subtask"}' 201 '"ok":true'
  req GET "/api/tasks/$TASK" "" 200 '"subtasks"'
  req POST "/tasks/$TASK/toggle" "" 303
else
  fail "toggle task target"
fi

PID=$(idof "$(loc POST /projects "name=Smoke+project&description=End+to+end&color=blue&default_view=list")")
[ -n "$PID" ] && req GET "/projects/$PID" "" 200 "Smoke project" || fail "create project redirect"
req POST "/projects/$PID/sections" "name=Backlog" 303
req POST /areas "name=Work&color=blue" 303
req POST /tasks "title=Board+task&project_id=$PID&priority=2" 303
req GET /projects "" 200 "Work"

HID=$(idof "$(loc POST /habits "name=Deep+work&description=Focus&protocol=90/20&target_minutes=90&unit=minutes")")
[ -n "$HID" ] && req POST "/habits/$HID/check" "" 303 || fail "create habit redirect"
[ -n "$HID" ] && req POST "/habits/$HID/log" "minutes=45&note=Solid" 303
[ -n "$HID" ] && req GET "/habits/$HID" "" 200 "Deep work"

BID=$(idof "$(loc POST /books "title=Smoke+Book&author=Test+Author&total_pages=100&status=reading")")
[ -n "$BID" ] && req POST "/books/$BID/progress" "page=12&note=Started" 303 || fail "create book redirect"
[ -n "$BID" ] && req GET "/library" "" 200 "Smoke Book"

loc POST /ideas "title=Smoke+idea&body=A+real+idea&section=products" >/dev/null
req GET /ideas "" 200 "Smoke idea"
IID=$(curl -sS -b "$JAR" "$BASE/ideas" | grep -o '/ideas/[0-9a-f-]*/promote' | head -1 | cut -d/ -f3)
[ -n "$IID" ] && req POST "/ideas/$IID/promote" "to=task" 303 || fail "idea promote target"
req GET /tasks "" 200 "Smoke idea"

req POST /inbox "title=Read+the+RFC&note=Later" 303
req GET /inbox "" 200 "Read the RFC"

NID=$(idof "$(loc POST /notes "title=Smoke+note&kind=note")")
[ -n "$NID" ] && req GET "/notes/$NID" "" 200 "Smoke note" || fail "create note redirect"
if [ -n "$NID" ]; then
  json POST "/api/notes/$NID" '{"markdown":"# Smoke note\n\nSee [[Second note]] and $O(n)$.\n\n- [ ] task"}' 200 '"html"'
  req GET "/api/notes/$NID/preview" "" 200 "backlinks"
  req POST "/notes/$NID/meta" "tags=smoke,test&aliases=sm&status=active" 303
  req GET "/notes/$NID" "" 200 "/dist/editor.js"
  page=$(curl -sS -b "$JAR" "$BASE/notes/$NID")
  if printf '%s' "$page" | grep -qF '[[Smoke note]]'; then
    pass "backlinks hint renders note title"
  else
    fail "backlinks hint missing [[Smoke note]]"
  fi
  if printf '%s' "$page" | grep -qF 'record.title.as_str'; then
    fail "backlinks hint leaks Rust source"
  else
    pass "backlinks hint has no Rust source"
  fi
  ids=$(printf '%s' "$page" | grep -o 'id="pf-save-state"' | wc -l | tr -d ' ')
  [ "$ids" = "1" ] && pass "single pf-save-state id" || fail "pf-save-state id count: $ids"
  printf '%s' "$page" | grep -qF 'data-save-state="true"' && pass "note has local save state" || fail "note missing local save state"
  wids=$(printf '%s' "$page" | grep -o 'id="pf-word-count"' | wc -l | tr -d ' ')
  [ "$wids" = "1" ] && pass "single pf-word-count id" || fail "pf-word-count id count: $wids"
  printf '%s' "$page" | grep -qF 'data-word-count="true"' && pass "note has local word count" || fail "note missing local word count"
fi
req POST /notes "title=Second+note&kind=note" 303
req POST /folders "name=Research" 303
req GET /templates "" 200
req GET /graph "" 200 "Graph"
req GET "/api/graph" "" 200 "nodes"
req GET "/api/wikilinks?q=Sec" "" 200 "Second"
req GET "/api/search?q=Smoke" "" 200 "Smoke"
req GET "/api/picker" "" 200 "Smoke"

BOARD=$(idof "$(loc POST /boards "title=Smoke+board")")
[ -n "$BOARD" ] && req GET "/boards/$BOARD" "" 200 "Smoke board" || fail "create board redirect"
req GET /boards "" 200 'data-page-title="Whiteboards"'
[ -n "$BOARD" ] && req GET "/boards/$BOARD" "" 200 'data-page-title="Board"'
req GET /activity "" 200 'data-page-title="Activity"'
req GET /files "" 200 'data-page-title="Files"'
if [ -n "$BOARD" ]; then
  json GET "/api/boards/$BOARD" "" 200 "objects"
  json PUT "/api/boards/$BOARD" '{"board":{"version":1,"objects":[{"id":"n1","type":"text","x":10,"y":10,"width":160,"height":40,"text":"smoke board text"}],"edges":[]}}' 200 '"ok":true'
  req GET "/search?q=smoke%20board" "" 200 "Smoke board"
fi

req POST /journals "name=Personal&description=Daily&color=dot-amber" 303
JID=$(idof "$(loc POST /journals "name=Personal&description=Daily&color=dot-amber")")
if [ -n "$JID" ]; then
  ENTRY=$(loc POST "/journal/$JID/new" "date=2026-12-06")
  EID=$(idof "$ENTRY")
  [ -n "$EID" ] && req GET "/journal/entry/$EID" "" 200 || fail "journal entry redirect"
  if [ -n "$EID" ]; then
    json POST "/api/journal/$EID" '{"markdown":"# Today\n\nA private smoke thought.","title":"Smoke day"}' 200 '"saved_at"'
    req GET "/journal/entry/$EID" "" 200 "A private smoke thought"
    req GET "/journal/entry/$EID" "" 200 "/dist/editor.js"
    req POST "/journal/$JID/settings" "name=Personal&description=Daily&color=dot-amber&passcode=1234" 303
    req GET "/journal/entry/$EID" "" 200
    req POST "/journal/$JID/unlock" "passcode=1234" 303
    req GET "/journal/entry/$EID" "" 200 "A private smoke thought"
  fi
  req GET "/journal/$JID/calendar" "" 200
  req GET /journal/timeline "" 200
fi

req GET /review "" 200 "Weekly review"
req POST /review "week_start=2026-11-30&wins=Shipped&needs_attention=Tests&reflection=Good+week" 303
req GET /activity "" 200 "Activity"
req GET /search?q=Smoke "" 200 "Smoke"
req POST /searches "name=Smoke+search&query=Smoke" 303
req GET /search?q=Smoke "" 200 "Smoke search"
req GET /export/json "" 200 "notes"

printf 'plain text attachment' > "$OUT"
code=$(curl -sS -b "$JAR" -F "file=@$OUT;type=text/plain" -o "$OUT.resp" -w '%{http_code}' "$BASE/media")
if [ "$code" = 201 ] || [ "$code" = 200 ]; then
  pass "POST /media $code"
  MID=$(sed -n 's/.*"id":"\([0-9a-f-]*\)".*/\1/p' "$OUT.resp")
  if [ -n "$MID" ]; then
    code=$(curl -sS -b "$JAR" -o "$OUT.file" -w '%{http_code}' "$BASE/media/$MID")
    [ "$code" = 200 ] && pass "GET /media/$MID 200" || fail "GET /media/$MID -> $code"
  fi
else
  fail "POST /media -> $code"
fi
req GET /files "" 200
req GET /settings "" 200 "$EMAIL"

req POST /notes/quick "kind=note" 303
req GET /journal/today "" 303

code=$(curl -sS -b "$JAR" -c "$JAR" -X POST -o /dev/null -w '%{http_code}' "$BASE/logout")
[ "$code" = 303 ] && pass "POST /logout 303" || fail "POST /logout -> $code"
code=$(curl -sS -X POST -d "email=$EMAIL&password=$PASS" -o /dev/null -w '%{http_code}' "$BASE/login")
[ "$code" = 303 ] && pass "POST /login 303" || fail "POST /login -> $code"

echo
if [ "$FAIL" -eq 0 ]; then
  echo "all smoke checks passed"
else
  echo "$FAIL smoke check(s) failed"
fi
exit "$FAIL"
