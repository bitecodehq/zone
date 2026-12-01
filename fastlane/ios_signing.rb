# frozen_string_literal: true

require 'base64'
require 'fileutils'
require 'match'
require 'securerandom'
require 'tmpdir'

class IosSigning
  CERTIFICATE = 'IOS_CERTIFICATE'
  CERTIFICATE_PASSWORD = 'IOS_CERTIFICATE_PASSWORD'
  MOBILE_PROVISION = 'IOS_MOBILE_PROVISION'
  CERTIFICATE_FILE = 'certificate.p12'
  PROFILE_TYPE = 'appstore'
  PLATFORM = 'ios'

  def self.profile_variable(app_identifier)
    Match::Utils.environment_variable_name_profile_path(
      app_identifier: app_identifier,
      type: PROFILE_TYPE,
      platform: PLATFORM,
    )
  end

  def initialize(keychain:, environment:, app_identifier:, variables: ENV)
    @keychain = keychain
    @environment = environment
    @app_identifier = app_identifier
    @variables = variables
  end

  def export
    profile = File.binread(@variables.fetch(self.class.profile_variable(@app_identifier)))
    password = SecureRandom.hex
    certificate = export_certificate(password)

    @environment.export(CERTIFICATE, Base64.strict_encode64(certificate), secret: true)
    @environment.export(CERTIFICATE_PASSWORD, password, secret: true)
    @environment.export(MOBILE_PROVISION, Base64.strict_encode64(profile), secret: true)
  end

  private

  def export_certificate(password)
    directory = Dir.mktmpdir
    destination = File.join(directory, CERTIFICATE_FILE)
    @keychain.export_identities(password: password, destination: destination)
    File.binread(destination)
  ensure
    FileUtils.remove_entry(directory) if directory
  end
end
