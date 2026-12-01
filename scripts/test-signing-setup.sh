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
readonly generated_password='0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef'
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
        if [ -n "${FAKE_AWS_EXPORT_FAILS:-}" ]; then
            printf 'Unable to locate credentials\n' >&2
            exit 255
        fi
        if [ -n "${FAKE_AWS_EXPORT_EMPTY:-}" ]; then
            exit 0
        fi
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
        if [ -n "${FAKE_SECURITY_LOCKED:-}" ]; then
            printf 'security: SecKeychainSearchCopyNext: User interaction is not allowed.\n' >&2
            exit 36
        fi
        if [ ! -f "$keychain" ]; then
            printf 'security: SecKeychainSearchCopyNext: The specified item could not be found in the keychain.\n' >&2
            exit 44
        fi
        cat "$keychain"
        printf '\n'
        ;;
    -i)
        while IFS= read -r line; do
            printf '%s\n' "$line" >> "$FAKE_STATE/security-stdin"
            eval "set -- $line"
            [ "$1" = add-generic-password ] || exit 64
            shift
            update=''
            value=''
            while [ $# -gt 0 ]; do
                case $1 in
                    -U) update=1 ;;
                    -w) value=$2; shift ;;
                    -s|-a) shift ;;
                    *) exit 64 ;;
                esac
                shift
            done
            if [ -n "${FAKE_SECURITY_ADD_FAILS:-}" ]; then
                printf 'add-generic-password: returned -25308\n' >&2
                exit 1
            fi
            if [ -f "$keychain" ] && [ -z "$update" ]; then
                printf 'add-generic-password: returned -25299\n' >&2
                exit 45
            fi
            printf '%s' "${FAKE_SECURITY_STORES:-$value}" > "$keychain"
        done
        ;;
    *) exit 64 ;;
esac
SECURITY

cat > "$directory/bin/openssl" <<'OPENSSL'
#!/usr/bin/env bash
printf 'openssl %s\n' "$*" >> "$FAKE_STATE/calls"
[ "$*" = 'rand -hex 32' ] || exit 64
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
if [ "${FAKE_FAILING_LANE:-}" = "$3" ]; then
    printf '[!] match failed\n' >&2
    exit 1
fi
BUNDLE

cat > "$directory/bin/gh" <<'GH'
#!/usr/bin/env bash
printf 'gh %s\n' "$*" >> "$FAKE_STATE/calls"
case "$1 $2" in
    'variable get')
        if [ -n "${FAKE_GH_BROKEN:-}" ]; then
            printf 'HTTP 401: Bad credentials (https://api.github.com/repos/bitecodehq/zone/actions/variables/APPLE_TEAM_ID)\n' >&2
            exit 1
        fi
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
unset APPLE_TEAM_ID FASTLANE_USER MATCH_PASSWORD FAKE_AWS_EXPIRED FAKE_AWS_EXPORT_FAILS FAKE_AWS_EXPORT_EMPTY \
    FAKE_SECURITY_LOCKED FAKE_SECURITY_ADD_FAILS FAKE_SECURITY_STORES FAKE_FAILING_LANE FAKE_GH_BROKEN FAKE_GH_TEAM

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
    : > "$state/security-stdin"
}

run() {
    status=0
    output=$(cd "$directory" && bash "$script" "$@" 2>&1) || status=$?
    calls=$(cat "$state/calls")
    stdin=$(cat "$state/security-stdin")
}

calls_to() {
    grep -c "^$1" "$state/calls" || true
}

untouched_remote() {
    check "$1 runs no lane" 0 "$(calls_to 'bundle ')"
    check "$1 sets no secret" 0 "$(calls_to 'gh secret set')"
    check "$1 sets no variable" 0 "$(calls_to 'gh variable set')"
}

reset
FAKE_AWS_EXPIRED=1 run "$team"
check 'an expired AWS session exits 1' 1 "$status"
contains 'an expired AWS session names the login command' 'aws login --profile bitecode' "$output"
check 'an expired AWS session calls only sts' 'aws sts get-caller-identity --profile bitecode' "$calls"

reset
FAKE_AWS_EXPORT_FAILS=1 run "$team"
check 'a failed credential export exits 1' 1 "$status"
contains 'a failed credential export says so' 'Could not export the AWS credentials for profile bitecode' "$output"
contains 'a failed credential export names the login command' 'aws login --profile bitecode' "$output"
check 'a failed credential export touches no keychain' 0 "$(calls_to 'security ')"
untouched_remote 'a failed credential export'

reset
FAKE_AWS_EXPORT_EMPTY=1 run "$team"
check 'an empty credential export exits 1' 1 "$status"
contains 'an empty credential export says so' 'printed nothing' "$output"
untouched_remote 'an empty credential export'

reset
FASTLANE_USER=$apple_id run "$team"
check 'a first run exits 0' 0 "$status"
contains 'a first run looks up the keychain item' 'security find-generic-password -s zone-match-password -a tester -w' "$calls"
check 'a first run generates one password' 1 "$(calls_to openssl)"
check 'a first run reads the keychain back after storing' 2 "$(calls_to 'security find-generic-password')"
contains 'a first run stores the password through security -i' 'security -i' "$calls"
check 'a first run sends the keychain command on stdin' "add-generic-password -U -s \"zone-match-password\" -a \"tester\" -w \"$generated_password\"" "$stdin"
check 'a first run keeps the password in the keychain' "$generated_password" "$(cat "$state/keychain")"
check 'a first run sends the generated password on stdin' "$generated_password" "$(cat "$state/secret")"
contains 'a first run exports the AWS session' 'aws configure export-credentials --profile bitecode --format env' "$calls"
lacks 'a first run prints no generated password' "$generated_password" "$output"
lacks 'a first run puts the password in no argv' "$generated_password" "$calls"

expected_lanes="argv=exec fastlane ios signing_setup
directory=$sandbox
MATCH_PASSWORD=$generated_password
APPLE_TEAM_ID=$team
FASTLANE_USER=$apple_id
AWS_ACCESS_KEY_ID=fake-access-key
argv=exec fastlane mac signing_setup
directory=$sandbox
MATCH_PASSWORD=$generated_password
APPLE_TEAM_ID=$team
FASTLANE_USER=$apple_id
AWS_ACCESS_KEY_ID=fake-access-key"
check 'the ios lane runs before the mac lane from the repository root with the session' "$expected_lanes" "$(cat "$state/lanes")"
lacks 'a set FASTLANE_USER prints no warning' 'FASTLANE_USER is unset' "$output"

reset
: > "$state/keychain"
run "$team"
check 'an empty keychain item exits 0' 0 "$status"
check 'an empty keychain item counts as absent' 1 "$(calls_to openssl)"
contains 'an empty keychain item is updated in place' "add-generic-password -U -s \"zone-match-password\"" "$stdin"
check 'an empty keychain item is replaced by the generated password' "$generated_password" "$(cat "$state/secret")"

reset
FAKE_SECURITY_ADD_FAILS=1 run "$team"
check 'a failed keychain write exits 1' 1 "$status"
contains 'a failed keychain write says so' 'Could not store the match password in the login keychain' "$output"
lacks 'a failed keychain write claims nothing was stored' 'stored it in the login keychain' "$output"
untouched_remote 'a failed keychain write'

reset
FAKE_SECURITY_STORES=something-else run "$team"
check 'a keychain read-back mismatch exits 1' 1 "$status"
contains 'a keychain read-back mismatch says so' 'does not hold the match password just stored' "$output"
untouched_remote 'a keychain read-back mismatch'

reset
printf '%s' "$stored_password" > "$state/keychain"
FAKE_SECURITY_LOCKED=1 run "$team"
check 'an unreadable keychain exits 1' 1 "$status"
contains 'an unreadable keychain says so' 'Could not read zone-match-password from the login keychain' "$output"
check 'an unreadable keychain generates no password' 0 "$(calls_to openssl)"
check 'an unreadable keychain overwrites nothing' '' "$stdin"
check 'an unreadable keychain keeps the stored password' "$stored_password" "$(cat "$state/keychain")"
untouched_remote 'an unreadable keychain'

reset
USER='test er' run "$team"
check 'an account with a space exits 0' 0 "$status"
check 'an account with a space is quoted for security -i' "add-generic-password -U -s \"zone-match-password\" -a \"test er\" -w \"$generated_password\"" "$stdin"
check 'an account with a space reaches the secret' "$generated_password" "$(cat "$state/secret")"

lane_runs=1
for lane in ios mac; do
    reset
    printf '%s' "$stored_password" > "$state/keychain"
    FAKE_FAILING_LANE=$lane run "$team"
    check "a failing $lane lane exits non-zero" 1 "$status"
    check "a failing $lane lane stops the remaining lanes" "$lane_runs" "$(calls_to 'bundle ')"
    check "a failing $lane lane sets no secret" 0 "$(calls_to 'gh secret set')"
    check "a failing $lane lane sets no variable" 0 "$(calls_to 'gh variable set')"
    lane_runs=$((lane_runs + 1))
done

reset
printf '%s' "$stored_password" > "$state/keychain"
run "$team"
check 'a rerun exits 0' 0 "$status"
check 'a rerun generates no password' 0 "$(calls_to openssl)"
check 'a rerun writes no keychain item' '' "$stdin"
lacks 'a rerun runs no security -i' 'security -i' "$calls"
check 'a rerun sends the stored password on stdin' "$stored_password" "$(cat "$state/secret")"
contains 'a rerun sets the secret in the signing environment' 'gh secret set MATCH_PASSWORD --env signing -R bitecodehq/zone' "$calls"
check 'a rerun sets the team variable on the repository' "variable set APPLE_TEAM_ID -R bitecodehq/zone --body $team" "$(cat "$state/variable")"
lacks 'a rerun prints no stored password' "$stored_password" "$output"
lacks 'a rerun puts the password in no argv' "$stored_password" "$calls"
contains 'an unset FASTLANE_USER warns' 'warning: FASTLANE_USER is unset' "$output"
contains 'an unset FASTLANE_USER reaches the lanes empty' 'FASTLANE_USER=
' "$(cat "$state/lanes")"
check 'both lanes get the stored password' 2 "$(grep -c "^MATCH_PASSWORD=$stored_password$" "$state/lanes")"
contains 'the summary names the signing environment' 'secret in the signing environment' "$output"
contains 'the summary says reruns renew expired certificates' 'renews expired certificates' "$output"
contains 'the summary says how to replace a revoked iOS certificate' 'bundle exec fastlane match nuke distribution' "$output"
contains 'the summary says how to replace a revoked macOS certificate' 'bundle exec fastlane match nuke developer_id' "$output"
contains 'the summary offers deleting the bucket objects' 'delete its objects from the bucket' "$output"

order=$(grep -e '^bundle exec fastlane' -e '^gh secret set' "$state/calls" | cut -d' ' -f1,4 | tr '\n' ' ')
check 'the secret is set after both lanes succeed' 'bundle ios bundle mac gh MATCH_PASSWORD ' "$order"

for malformed in abcde12345 ABCDE1234 ABCDE123456 'ABCDE 1234'; do
    reset
    run "$malformed"
    check "team '$malformed' exits 2" 2 "$status"
    contains "team '$malformed' prints usage" 'FASTLANE_USER=<Apple ID> scripts/signing-setup.sh <team id>' "$output"
    contains "team '$malformed' says where to find the team ID" 'https://developer.apple.com/account' "$output"
    contains "team '$malformed' names Membership details" 'Membership details' "$output"
    contains "team '$malformed' says the AWS session must outlast the run" 'the session must outlast the run' "$output"
    check "team '$malformed' calls nothing" '' "$calls"
done

reset
printf '%s' "$stored_password" > "$state/keychain"
APPLE_TEAM_ID=$team run
check 'a team from the environment exits 0' 0 "$status"
check 'a team from the environment skips gh variable get' 0 "$(calls_to 'gh variable get')"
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

reset
FAKE_GH_BROKEN=1 run
check 'a failing gh team lookup exits 1' 1 "$status"
contains 'a failing gh team lookup says the variable could not be read' 'Could not read the APPLE_TEAM_ID variable from bitecodehq/zone' "$output"
contains 'a failing gh team lookup passes on the gh error' 'Bad credentials' "$output"
lacks 'a failing gh team lookup is not mistaken for a missing team' 'usage:' "$output"
check 'a failing gh team lookup calls only gh variable get' 'gh variable get APPLE_TEAM_ID -R bitecodehq/zone' "$calls"

if [ "$failures" -ne 0 ]; then
    printf '%s signing-setup check(s) failed\n' "$failures" >&2
    exit 1
fi
printf 'signing-setup: all checks passed\n'
