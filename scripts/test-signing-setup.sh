#!/usr/bin/env bash
set -euo pipefail

source=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)/signing-setup.sh
directory=$(mktemp -d)
trap 'rm -rf "$directory"' EXIT HUP INT TERM

sandbox=$directory/zone
script=$sandbox/scripts/signing-setup.sh
state=$directory/state
mkdir -p "$directory/bin" "$sandbox/scripts" "$state"
cp "$source" "$script"
sandbox=$(CDPATH='' cd -- "$sandbox" && pwd -P)

readonly team='ABCDE12345'
readonly stored_password='stored-match-password-0001'
readonly generated_password='generated-match-password-0002'
readonly apple_id='holder@example.com'

cat > "$directory/bin/aws" <<'AWS'
#!/usr/bin/env bash
printf 'aws %s\n' "$*" >> "$FAKE_STATE/calls"
case "$1 $2" in
    'sts get-caller-identity')
        if [ -n "${FAKE_AWS_EXPIRED:-}" ]; then
            printf 'Error when retrieving token from sso: Token has expired\n' >&2
            exit 255
        fi
        printf '{"Account":"123456789012"}\n'
        ;;
    'configure export-credentials')
        printf 'export AWS_ACCESS_KEY_ID=fake-access-key\n'
        printf 'export AWS_SECRET_ACCESS_KEY=fake-secret-key\n'
        printf 'export AWS_SESSION_TOKEN=fake-session-token\n'
        ;;
    *) exit 64 ;;
esac
AWS

cat > "$directory/bin/security" <<'SECURITY'
#!/usr/bin/env bash
printf 'security %s\n' "$*" >> "$FAKE_STATE/calls"
keychain=$FAKE_STATE/keychain
case $1 in
    find-generic-password)
        if [ ! -f "$keychain" ]; then
            printf 'security: SecKeychainSearchCopyNext: The specified item could not be found in the keychain.\n' >&2
            exit 44
        fi
        cat "$keychain"
        printf '\n'
        ;;
    add-generic-password)
        shift
        while [ $# -gt 0 ]; do
            if [ "$1" = -w ]; then
                printf '%s' "$2" > "$keychain"
            fi
            shift
        done
        ;;
    *) exit 64 ;;
esac
SECURITY

cat > "$directory/bin/openssl" <<'OPENSSL'
#!/usr/bin/env bash
printf 'openssl %s\n' "$*" >> "$FAKE_STATE/calls"
[ "$*" = 'rand -base64 32' ] || exit 64
printf '%s\n' "$FAKE_GENERATED_PASSWORD"
OPENSSL

cat > "$directory/bin/bundle" <<'BUNDLE'
#!/usr/bin/env bash
printf 'bundle %s\n' "$*" >> "$FAKE_STATE/calls"
{
    printf 'argv=%s\n' "$*"
    printf 'directory=%s\n' "$(pwd -P)"
    printf 'MATCH_PASSWORD=%s\n' "${MATCH_PASSWORD:-}"
    printf 'APPLE_TEAM_ID=%s\n' "${APPLE_TEAM_ID:-}"
    printf 'FASTLANE_USER=%s\n' "${FASTLANE_USER:-}"
    printf 'AWS_ACCESS_KEY_ID=%s\n' "${AWS_ACCESS_KEY_ID:-}"
} >> "$FAKE_STATE/lanes"
BUNDLE

cat > "$directory/bin/gh" <<'GH'
#!/usr/bin/env bash
printf 'gh %s\n' "$*" >> "$FAKE_STATE/calls"
case "$1 $2" in
    'variable get')
        if [ -z "${FAKE_GH_TEAM:-}" ]; then
            printf 'variable APPLE_TEAM_ID was not found\n' >&2
            exit 1
        fi
        printf '%s\n' "$FAKE_GH_TEAM"
        ;;
    'secret set')
        cat > "$FAKE_STATE/secret"
        ;;
    'variable set')
        printf '%s\n' "$*" > "$FAKE_STATE/variable"
        ;;
    *) exit 64 ;;
esac
GH

chmod +x "$directory"/bin/*

PATH=$directory/bin:$PATH
FAKE_STATE=$state
FAKE_GENERATED_PASSWORD=$generated_password
USER=tester
export PATH FAKE_STATE FAKE_GENERATED_PASSWORD USER
unset APPLE_TEAM_ID FASTLANE_USER FAKE_AWS_EXPIRED FAKE_GH_TEAM MATCH_PASSWORD

failures=0

check() {
    if [ "$2" != "$3" ]; then
        printf 'FAIL %s\n expected: %s\n      got: %s\n' "$1" "$2" "$3" >&2
        failures=$((failures + 1))
    fi
}

contains() {
    if [[ $3 != *"$2"* ]]; then
        printf 'FAIL %s\n missing: %s\n in: %s\n' "$1" "$2" "$3" >&2
        failures=$((failures + 1))
    fi
}

lacks() {
    if [[ $3 == *"$2"* ]]; then
        printf 'FAIL %s\n unexpected: %s\n in: %s\n' "$1" "$2" "$3" >&2
        failures=$((failures + 1))
    fi
}

reset() {
    rm -f "$state"/*
    : > "$state/calls"
    : > "$state/lanes"
}

run() {
    status=0
    output=$(cd "$directory" && bash "$script" "$@" 2>&1) || status=$?
    calls=$(cat "$state/calls")
}

calls_to() {
    grep -c "^$1 " "$state/calls" || true
}

reset
FAKE_AWS_EXPIRED=1 run "$team"
check 'an expired AWS session exits 1' 1 "$status"
contains 'an expired AWS session names the login command' 'aws login --profile bitecode' "$output"
check 'an expired AWS session calls only sts' 'aws sts get-caller-identity --profile bitecode' "$calls"

reset
FASTLANE_USER=$apple_id run "$team"
check 'a first run exits 0' 0 "$status"
contains 'a first run looks up the keychain item' 'security find-generic-password -s zone-match-password -a tester -w' "$calls"
check 'a first run generates one password' 1 "$(calls_to openssl)"
contains 'a first run stores the password in the keychain' "security add-generic-password -s zone-match-password -a tester -w $generated_password" "$calls"
check 'a first run sends the generated password on stdin' "$generated_password" "$(cat "$state/secret")"
contains 'a first run exports the AWS session' 'aws configure export-credentials --profile bitecode --format env' "$calls"
lacks 'a first run prints no generated password' "$generated_password" "$output"
lacks 'a first run gives gh no password' "$generated_password" "$(grep '^gh ' "$state/calls")"

expected_lanes="argv=exec fastlane mac signing_setup
directory=$sandbox
MATCH_PASSWORD=$generated_password
APPLE_TEAM_ID=$team
FASTLANE_USER=$apple_id
AWS_ACCESS_KEY_ID=fake-access-key
argv=exec fastlane ios signing_setup
directory=$sandbox
MATCH_PASSWORD=$generated_password
APPLE_TEAM_ID=$team
FASTLANE_USER=$apple_id
AWS_ACCESS_KEY_ID=fake-access-key"
check 'both lanes run in order from the repository root with the session' "$expected_lanes" "$(cat "$state/lanes")"
lacks 'a set FASTLANE_USER prints no warning' 'FASTLANE_USER is unset' "$output"

reset
printf '%s' "$stored_password" > "$state/keychain"
run "$team"
check 'a rerun exits 0' 0 "$status"
check 'a rerun generates no password' 0 "$(calls_to openssl)"
lacks 'a rerun adds no keychain item' 'add-generic-password' "$calls"
check 'a rerun sends the stored password on stdin' "$stored_password" "$(cat "$state/secret")"
contains 'a rerun sets the secret on the repository' 'gh secret set MATCH_PASSWORD -R bitecodehq/zone' "$calls"
check 'a rerun sets the team variable' "variable set APPLE_TEAM_ID -R bitecodehq/zone --body $team" "$(cat "$state/variable")"
lacks 'a rerun prints no stored password' "$stored_password" "$output"
lacks 'a rerun gives gh no password' "$stored_password" "$(grep '^gh ' "$state/calls")"
lacks 'a rerun gives bundle no password' "$stored_password" "$(grep '^bundle ' "$state/calls")"
contains 'an unset FASTLANE_USER warns' 'warning: FASTLANE_USER is unset' "$output"
contains 'an unset FASTLANE_USER reaches the lanes empty' 'FASTLANE_USER=
' "$(cat "$state/lanes")"
check 'both lanes get the stored password' 2 "$(grep -c "^MATCH_PASSWORD=$stored_password$" "$state/lanes")"
contains 'the summary says reruns renew only expired certificates' 'renews only expired certificates' "$output"

order=$(grep -n -e '^bundle exec fastlane ios' -e '^gh secret set' "$state/calls" | cut -d: -f2 | cut -d' ' -f1 | tr '\n' ' ')
check 'the secret is set after the lanes succeed' 'bundle gh ' "$order"

for malformed in abcde12345 ABCDE1234 ABCDE123456 'ABCDE 1234'; do
    reset
    run "$malformed"
    check "team '$malformed' exits 2" 2 "$status"
    contains "team '$malformed' prints usage" 'FASTLANE_USER=<Apple ID> scripts/signing-setup.sh <team id>' "$output"
    contains "team '$malformed' says where to find the team ID" 'https://developer.apple.com/account' "$output"
    contains "team '$malformed' names Membership details" 'Membership details' "$output"
    check "team '$malformed' calls nothing" '' "$calls"
done

reset
printf '%s' "$stored_password" > "$state/keychain"
APPLE_TEAM_ID=$team run
check 'a team from the environment exits 0' 0 "$status"
check 'a team from the environment skips gh variable get' '' "$(grep '^gh variable get' "$state/calls" || true)"
check 'a team from the environment reaches the lanes' 2 "$(grep -c "^APPLE_TEAM_ID=$team$" "$state/lanes")"

reset
printf '%s' "$stored_password" > "$state/keychain"
FAKE_GH_TEAM=ZYXWV98765 run
check 'a team from the repository variable exits 0' 0 "$status"
contains 'a team from the repository variable is read from gh' 'gh variable get APPLE_TEAM_ID -R bitecodehq/zone' "$calls"
check 'a team from the repository variable reaches the lanes' 2 "$(grep -c '^APPLE_TEAM_ID=ZYXWV98765$' "$state/lanes")"

reset
run
check 'no team anywhere exits 2' 2 "$status"
contains 'no team anywhere prints usage' 'usage:' "$output"
check 'no team anywhere calls only gh variable get' 'gh variable get APPLE_TEAM_ID -R bitecodehq/zone' "$calls"

if [ "$failures" -ne 0 ]; then
    printf '%s signing-setup check(s) failed\n' "$failures" >&2
    exit 1
fi
printf 'signing-setup: all checks passed\n'
