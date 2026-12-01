# frozen_string_literal: true

require 'tmpdir'
require_relative '../keychain'
require_relative 'assertions'
require_relative 'recording_runner'

path = '/tmp/zone-signing.keychain-db'
identity = 'Developer ID Application: Bitecode Pty Ltd (ABCDE12345)'
identities = <<~OUTPUT
  1) 89ABCDEF0123456789ABCDEF0123456789ABCDEF "#{identity}"
     1 valid identities found
OUTPUT

runner = RecordingRunner.new(identities: identities)
keychain = Keychain.new(path: path, runner: runner)

assert_equal identity, keychain.identity(SigningIdentity::DEVELOPER_ID)
assert_equal [RecordingRunner::Call.new(
  command: ['security', 'find-identity', '-v', '-p', 'codesigning', path],
  log: true,
)], runner.calls

password = 'a1b2c3d4e5f6'
Dir.mktmpdir do |directory|
  destination = File.join(directory, 'identities.p12')
  keychain.export_identities(password: password, destination: destination)

  assert_equal RecordingRunner::Call.new(
    command: [
      'security', 'export', '-k', path, '-t', 'identities', '-f', 'pkcs12', '-P', password, '-o', destination
    ],
    log: false,
  ), runner.calls.last
end

assert_equal 2, runner.calls.length
assert runner.logged.none? { |call| call.command.include?(password) }, 'Password reached a logged command'

puts 'keychain_test passed'
