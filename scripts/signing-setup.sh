#!/usr/bin/env bash
# Creates or renews the Apple signing certificates and profiles in the fastlane
# match S3 store, then hands CI the match password and team ID.
# Run by the Apple Account Holder: FASTLANE_USER=<Apple ID> scripts/signing-setup.sh <team id>
set -euo pipefail

readonly profile='bitecode'
readonly repository='bitecodehq/zone'
readonly keychain_service='zone-match-password'
readonly team_variable='APPLE_TEAM_ID'
readonly password_secret='MATCH_PASSWORD'
readonly team_pattern='^[A-Z0-9]{10}$'

usage() {
    cat >&2 <<USAGE
usage: FASTLANE_USER=<Apple ID> scripts/signing-setup.sh <team id>

The team ID is ten capitals and digits. Find it at https://developer.apple.com/account
under Membership details. Without an argument it comes from \$$team_variable, then
from the $team_variable variable on $repository.
USAGE
    exit 2
}

resolve_team() {
    if [ -n "${1:-}" ]; then
        printf '%s' "$1"
    elif [ -n "${APPLE_TEAM_ID:-}" ]; then
        printf '%s' "$APPLE_TEAM_ID"
    else
        gh variable get "$team_variable" -R "$repository" 2>/dev/null || true
    fi
}

match_password() {
    local password
    if password=$(security find-generic-password -s "$keychain_service" -a "$USER" -w 2>/dev/null) && [ -n "$password" ]; then
        printf '%s' "$password"
        return
    fi
    password=$(openssl rand -base64 32)
    security add-generic-password -s "$keychain_service" -a "$USER" -w "$password"
    printf 'Generated a new match password and stored it in the login keychain as %s.\n' "$keychain_service" >&2
    printf '%s' "$password"
}

team=$(resolve_team "${1:-}")
if [[ ! $team =~ $team_pattern ]]; then
    usage
fi

if ! aws sts get-caller-identity --profile "$profile" >/dev/null; then
    printf "No AWS session for profile %s. Run 'aws login --profile %s' first.\n" "$profile" "$profile" >&2
    exit 1
fi
eval "$(aws configure export-credentials --profile "$profile" --format env)"

password=$(match_password)

if [ -z "${FASTLANE_USER:-}" ]; then
    printf 'warning: FASTLANE_USER is unset, so fastlane will prompt for the Account Holder Apple ID.\n' >&2
fi

cd "$(dirname "$0")/.."
for platform in mac ios; do
    MATCH_PASSWORD=$password APPLE_TEAM_ID=$team bundle exec fastlane "$platform" signing_setup
done

printf '%s' "$password" | gh secret set "$password_secret" -R "$repository"
gh variable set "$team_variable" -R "$repository" --body "$team"

printf 'Stored the %s secret and the %s variable (%s) on %s.\n' "$password_secret" "$team_variable" "$team" "$repository"
printf 'Rerun this script any time: it renews only expired certificates.\n'
