# frozen_string_literal: true

require 'tmpdir'
require_relative '../tauri_config'
require_relative 'assertions'

include Assertions

Dir.mktmpdir do |directory|
  path = File.join(directory, 'tauri.version.json')
  File.write(path, 'stale')

  json = TauriConfig.write(path, { version: '1.2.3', bundle: { iOS: { bundleVersion: '4' } } })

  assert_equal '{"version":"1.2.3","bundle":{"iOS":{"bundleVersion":"4"}}}', json
  assert_equal json, File.read(path)
end

puts 'tauri_config_test passed'
