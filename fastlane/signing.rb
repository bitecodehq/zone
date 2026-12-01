# frozen_string_literal: true

class Signing
  TEAM_VARIABLE = 'APPLE_TEAM_ID'
  BUCKET_VARIABLE = 'ZONE_SIGNING_BUCKET'
  DEFAULT_BUCKET = 'bitecode-zone-signing'
  REGION_VARIABLE = 'ZONE_SIGNING_REGION'
  DEFAULT_REGION = 'ap-southeast-2'
  STORAGE = 's3'

  def self.team_id(variables = ENV)
    team = variables[TEAM_VARIABLE]
    raise ArgumentError, "#{TEAM_VARIABLE} must be set to the Apple Developer team ID" if team.nil? || team.empty?

    team
  end

  def self.bucket(variables = ENV)
    setting(variables, BUCKET_VARIABLE, DEFAULT_BUCKET)
  end

  def self.region(variables = ENV)
    setting(variables, REGION_VARIABLE, DEFAULT_REGION)
  end

  def self.storage(variables = ENV)
    {
      storage_mode: STORAGE,
      s3_bucket: bucket(variables),
      s3_region: region(variables),
      team_id: team_id(variables),
    }
  end

  def self.setting(variables, name, default)
    value = variables[name]
    value.nil? || value.empty? ? default : value
  end
  private_class_method :setting
end
