# frozen_string_literal: true

require 'fastlane'
require 'deliver'
require 'match'
require 'pilot'
require_relative '../app_store_connect'
require_relative 'assertions'

reserved = [Match, Pilot, Deliver].flat_map do |tool|
  tool::Options.available_options.flat_map(&:env_names)
end

assert_includes reserved, 'APP_STORE_CONNECT_API_KEY'

[AppStoreConnect::KEY_ID, AppStoreConnect::ISSUER_ID, AppStoreConnect::PRIVATE_KEY].each do |name|
  assert !reserved.include?(name), "#{name} is read by match, pilot or deliver as an option"
end

puts 'app_store_connect_test passed'
