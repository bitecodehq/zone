# frozen_string_literal: true

require 'securerandom'
require_relative 'github_environment'
require_relative 'ios_signing'
require_relative 'keychain'
require_relative 'signing'
require_relative 'signing_identity'

class SigningLane
  KEYCHAIN_ARGUMENT = :keychain
  KEYCHAIN_TIMEOUT = 21_600
  IDENTITY_VARIABLE = 'APPLE_SIGNING_IDENTITY'
  APP_NAME = 'Zone'
  DEVELOPER_ID = { type: 'developer_id', platform: 'macos', skip_provisioning_profiles: true }.freeze
  APP_STORE = { type: IosSigning::PROFILE_TYPE, platform: IosSigning::PLATFORM }.freeze
  IMPORT = { readonly: true }.freeze
  SETUP = { readonly: false, renew_expired_certs: true }.freeze

  def initialize(actions:, variables: ENV)
    @actions = actions
    @variables = variables
  end

  def mac(keychain:)
    password = SecureRandom.hex
    create_keychain(keychain, password)
    @actions.match(**DEVELOPER_ID, **import(keychain, password))
    environment.export(IDENTITY_VARIABLE, keychain_at(keychain).identity(SigningIdentity::DEVELOPER_ID), secret: false)
  end

  def mac_setup
    @actions.match(**DEVELOPER_ID, **SETUP, **Signing.storage(@variables))
  end

  def ios(keychain:, app_identifier:)
    password = SecureRandom.hex
    create_keychain(keychain, password)
    begin
      @actions.match(**APP_STORE, app_identifier: app_identifier, **import(keychain, password))
      IosSigning.new(
        keychain: keychain_at(keychain),
        environment: environment,
        app_identifier: app_identifier,
        variables: @variables,
      ).export
    ensure
      keychain_at(keychain).delete
    end
  end

  def ios_setup(app_identifier:)
    @actions.produce(
      app_identifier: app_identifier,
      app_name: APP_NAME,
      skip_itc: true,
      team_id: Signing.team_id(@variables),
    )
    @actions.match(**APP_STORE, app_identifier: app_identifier, **SETUP, **Signing.storage(@variables))
  end

  private

  def create_keychain(path, password)
    @actions.create_keychain(
      path: path,
      password: password,
      unlock: true,
      timeout: KEYCHAIN_TIMEOUT,
      lock_after_timeout: true,
      add_to_search_list: true,
      default_keychain: false,
    )
  end

  def import(path, password)
    { **IMPORT, keychain_name: path, keychain_password: password, **Signing.storage(@variables) }
  end

  def keychain_at(path)
    Keychain.new(path: path, runner: ->(*command, log:) { @actions.sh(*command, log: log) })
  end

  def environment
    GithubEnvironment.new(path: @variables.fetch(GithubEnvironment::VARIABLE))
  end
end
