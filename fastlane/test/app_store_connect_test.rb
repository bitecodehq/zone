# frozen_string_literal: true

require 'fastlane'
require 'deliver'
require 'match'
require 'pilot'
require 'produce'
require_relative '../app_store_connect'
require_relative 'assertions'

include Assertions

Fastlane.load_actions

options = [
  Match::Options.available_options,
  Pilot::Options.available_options,
  Deliver::Options.available_options,
  Produce::Options.available_options,
  Fastlane::Actions::LatestTestflightBuildNumberAction.available_options,
  Fastlane::Actions::AppStoreConnectApiKeyAction.available_options,
].flatten
reserved = options.flat_map { |option| Array(option.env_names) }

['APP_STORE_CONNECT_API_KEY', 'PRODUCE_APP_IDENTIFIER', 'APP_STORE_CONNECT_API_KEY_KEY_ID'].each do |name|
  assert_includes reserved, name
end

[AppStoreConnect::KEY_ID, AppStoreConnect::ISSUER_ID, AppStoreConnect::PRIVATE_KEY].each do |name|
  assert !reserved.include?(name), "#{name} is read by an App Store Connect action as an option"
end

puts 'app_store_connect_test passed'
