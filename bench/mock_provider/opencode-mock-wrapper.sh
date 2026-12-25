#!/bin/sh
DIR="$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)"
MOCK_LOG="$DIR/mock_requests_sandbox.log" python3 "$DIR/mock_llm.py" 47971 >"$DIR/mock.log" 2>&1 &
exec opencode "$@"
