# frozen_string_literal: true

class Signing
  TEAM_VARIABLE = 'APPLE_TEAM_ID'
  BUCKET_VARIABLE = 'ZONE_SIGNING_BUCKET'
  DEFAULT_BUCKET = 'bitecode-zone-signing'
  REGION = 'ap-southeast-2'
  STORAGE = 's3'
  KEYCHAIN_ARGUMENT = :keychain

  def self.team_id(variables = ENV)
    team = variables[TEAM_VARIABLE]
    raise ArgumentError, "#{TEAM_VARIABLE} must be set to the Apple Developer team ID" if team.nil? || team.empty?

    team
  end

  def self.bucket(variables = ENV)
    bucket = variables[BUCKET_VARIABLE]
    bucket.nil? || bucket.empty? ? DEFAULT_BUCKET : bucket
  end

  def self.storage(variables = ENV)
    {
      storage_mode: STORAGE,
      s3_bucket: bucket(variables),
      s3_region: REGION,
      team_id: team_id(variables),
    }
  end
end
