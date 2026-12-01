# frozen_string_literal: true

require 'base64'
require 'match'
require 'stringio'
require 'tempfile'
require_relative '../github_environment'
require_relative '../ios_signing'
require_relative '../keychain'
require_relative 'assertions'
require_relative 'recording_runner'

include Assertions

app_identifier = 'io.bitecode.zone'
profile_variable = Match::Utils.environment_variable_name_profile_path(
  app_identifier: app_identifier,
  type: 'appstore',
  platform: 'ios',
)
keychain_path = '/tmp/zone-signing.keychain-db'
certificate = "\x30\x82\x0A\xFF pkcs12".b
profile = "\x30\x80 mobileprovision".b

export_directory = lambda do |runner|
  command = runner.calls.last.command
  File.dirname(command[command.index(RecordingRunner::OUTPUT_FLAG) + 1])
end

assert_equal profile_variable, IosSigning.profile_variable(app_identifier)

Tempfile.create('github_env') do |environment_file|
  Tempfile.create(['profile', '.mobileprovision'], binmode: true) do |profile_file|
    profile_file.write(profile)
    profile_file.flush

    runner = RecordingRunner.new(RecordingRunner.writing(certificate))
    output = StringIO.new
    IosSigning.new(
      keychain: Keychain.new(path: keychain_path, runner: runner),
      environment: GithubEnvironment.new(path: environment_file.path, output: output),
      app_identifier: app_identifier,
      variables: { profile_variable => profile_file.path },
    ).export

    assert_equal 1, runner.calls.length
    call = runner.calls.first
    assert_equal false, call.log
    password = call.command[call.command.index('-P') + 1]
    assert_equal 32, password.length
    destination = call.command[call.command.index(RecordingRunner::OUTPUT_FLAG) + 1]
    assert_equal(
      ['security', 'export', '-k', keychain_path, '-t', 'identities', '-f', 'pkcs12', '-P', password, '-o', destination],
      call.command,
    )
    assert !File.exist?(export_directory.call(runner)), 'Temporary certificate directory survived a successful export'

    encoded_certificate = Base64.strict_encode64(certificate)
    encoded_profile = Base64.strict_encode64(profile)
    assert_equal(
      "::add-mask::#{encoded_certificate}\n::add-mask::#{password}\n::add-mask::#{encoded_profile}\n",
      output.string,
    )
    assert_equal(
      "IOS_CERTIFICATE=#{encoded_certificate}\nIOS_CERTIFICATE_PASSWORD=#{password}\nIOS_MOBILE_PROVISION=#{encoded_profile}\n",
      File.read(environment_file.path),
    )

    assert runner.logged.none? { |logged| logged.command.include?(password) }, 'Password reached a logged command'
    lines_with_password = output.string.lines.select { |line| line.include?(password) }
    assert_equal ["::add-mask::#{password}\n"], lines_with_password
  end
end

Tempfile.create('github_env') do |environment_file|
  Tempfile.create(['profile', '.mobileprovision'], binmode: true) do |profile_file|
    profile_file.write(profile)
    profile_file.flush

    runner = RecordingRunner.new(RuntimeError.new('security export failed'))
    output = StringIO.new
    signing = IosSigning.new(
      keychain: Keychain.new(path: keychain_path, runner: runner),
      environment: GithubEnvironment.new(path: environment_file.path, output: output),
      app_identifier: app_identifier,
      variables: { profile_variable => profile_file.path },
    )

    assert_raises(RuntimeError) { signing.export }
    assert !File.exist?(export_directory.call(runner)), 'Temporary certificate directory survived a failed export'
    assert_equal '', output.string
    assert_equal '', File.read(environment_file.path)
  end
end

Tempfile.create('github_env') do |environment_file|
  runner = RecordingRunner.new
  output = StringIO.new
  signing = IosSigning.new(
    keychain: Keychain.new(path: keychain_path, runner: runner),
    environment: GithubEnvironment.new(path: environment_file.path, output: output),
    app_identifier: app_identifier,
    variables: {},
  )

  error = assert_raises(KeyError) { signing.export }
  assert_includes error.message, profile_variable
  assert_equal [], runner.calls
  assert_equal '', output.string
  assert_equal '', File.read(environment_file.path)
end

puts 'ios_signing_test passed'
