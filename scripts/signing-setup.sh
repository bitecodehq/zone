#!/usr/bin/env bash
set -euo pipefail

readonly profile='bitecode'
readonly repository='bitecodehq/zone'
readonly environment='signing'
readonly keychain_service='zone-match-password'
readonly keychain_item_not_found=44
readonly team_variable='APPLE_TEAM_ID'
readonly password_secret='MATCH_PASSWORD'
readonly team_pattern='^[A-Z0-9]{10}$'
readonly password_pattern='^[0-9a-f]{64}$'

usage() {
    cat >&2 <<USAGE
usage: FASTLANE_USER=<Apple ID> scripts/signing-setup.sh <team id>

The team ID is ten capitals and digits. Find it at https://developer.apple.com/account
under Membership details. Without an argument it comes from \$$team_variable, then
from the $team_variable variable on $repository.

Run 'aws login --profile $profile' right before: the exported AWS credentials are
static, so the session must outlast the run.
USAGE
    exit 2
}

fail() {
    printf 'error: %s\n' "$1" >&2
    exit 1
}

resolve_team() {
    if [ -n "${1:-}" ]; then
        team=$1
        return
    fi
    if [ -n "${APPLE_TEAM_ID:-}" ]; then
        team=$APPLE_TEAM_ID
        return
    fi
    local output
    local status=0
    output=$(gh variable get "$team_variable" -R "$repository" 2>&1) || status=$?
    if [ "$status" -eq 0 ]; then
        team=$output
    elif [[ $output == *'was not found'* ]]; then
        team=''
    else
        fail "Could not read the $team_variable variable from $repository (gh exited $status): $output"
    fi
}

export_aws_credentials() {
    if ! aws sts get-caller-identity --profile "$profile" >/dev/null; then
        fail "No AWS session for profile $profile. Run 'aws login --profile $profile' first."
    fi
    local credentials
    credentials=$(aws configure export-credentials --profile "$profile" --format env) \
        || fail "Could not export the AWS credentials for profile $profile. Run 'aws login --profile $profile' and retry."
    if [ -z "$credentials" ]; then
        fail "Exporting the AWS credentials for profile $profile printed nothing. Run 'aws login --profile $profile' and retry."
    fi
    eval "$credentials"
}

read_keychain_password() {
    local status=0
    keychain_password=$(security find-generic-password -s "$keychain_service" -a "$USER" -w 2>/dev/null) || status=$?
    if [ "$status" -eq "$keychain_item_not_found" ]; then
        keychain_password=''
    elif [ "$status" -ne 0 ]; then
        fail "Could not read $keychain_service from the login keychain (security exited $status). Unlock the keychain and retry."
    fi
}

store_new_password() {
    password=$(openssl rand -hex 32) || fail 'openssl could not generate a match password.'
    if [[ ! $password =~ $password_pattern ]]; then
        fail 'openssl printed something other than 32 random bytes in hex.'
    fi
    printf 'add-generic-password -U -s "%s" -a "%s" -w "%s"\n' "$keychain_service" "$USER" "$password" | security -i \
        || fail 'Could not store the match password in the login keychain. Nothing was changed in S3 or GitHub.'
    read_keychain_password
    if [ "$keychain_password" != "$password" ]; then
        fail 'The login keychain does not hold the match password just stored. Nothing was changed in S3 or GitHub.'
    fi
    printf 'Generated a new match password and stored it in the login keychain as %s.\n' "$keychain_service" >&2
}

load_password() {
    read_keychain_password
    if [ -n "$keychain_password" ]; then
        password=$keychain_password
    else
        store_new_password
    fi
}

resolve_team "${1:-}"
if [[ ! $team =~ $team_pattern ]]; then
    usage
fi

export_aws_credentials
load_password

if [ -z "${FASTLANE_USER:-}" ]; then
    printf 'warning: FASTLANE_USER is unset, so fastlane will prompt for the Account Holder Apple ID.\n' >&2
fi

cd "$(dirname "$0")/.."
for platform in ios mac; do
    MATCH_PASSWORD=$password APPLE_TEAM_ID=$team bundle exec fastlane "$platform" signing_setup
done

printf '%s' "$password" | gh secret set "$password_secret" --env "$environment" -R "$repository"
gh variable set "$team_variable" -R "$repository" --body "$team"

printf 'Stored the %s secret in the %s environment and the %s variable (%s) on %s.\n' "$password_secret" "$environment" "$team_variable" "$team" "$repository"
printf 'Rerun this script any time: it renews expired certificates and keeps valid ones.\n'
printf "A revoked certificate is not replaced by a rerun. First run 'bundle exec fastlane match nuke distribution' (iOS)\n"
printf "or 'bundle exec fastlane match nuke developer_id' (macOS), or delete its objects from the bucket; see CONTRIBUTING.md.\n"
