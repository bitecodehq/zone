# frozen_string_literal: true

require 'fastlane'
require 'match'
require 'tempfile'
require_relative 'action_recorder'
require_relative 'assertions'
require_relative 'recording_runner'

include Assertions

repository = File.expand_path('../..', __dir__)
fastfile = File.join(repository, 'fastlane', 'Fastfile')
keychain_path = '/tmp/zone-signing.keychain-db'
team = 'ABCDE12345'
app_identifier = 'com.abnegate.zone'
profile_variable = Match::Utils.environment_variable_name_profile_path(
  app_identifier: app_identifier,
  type: 'appstore',
  platform: 'ios',
)
identity_hash = '89ABCDEF0123456789ABCDEF0123456789ABCDEF'
identities = <<~OUTPUT
  1) #{identity_hash} "Developer ID Application: Bitecode Pty Ltd (#{team})"
     1 valid identities found
OUTPUT
certificate = "\x30\x82\x0A\xFF pkcs12".b
storage = {
  storage_mode: 's3',
  s3_bucket: 'bitecode-zone-signing',
  s3_region: 'ap-southeast-2',
  team_id: team,
}
delete_keychain = RecordingRunner::Call.new(command: ['security', 'delete-keychain', keychain_path], log: true)

Dir.chdir(repository)
ENV['APPLE_TEAM_ID'] = team
ENV.delete('ZONE_SIGNING_BUCKET')
ENV.delete('ZONE_SIGNING_REGION')
ENV.delete(profile_variable)

load_fastfile = lambda do |recorder, shell|
  fast_file = Fastlane::FastFile.new
  fast_file.runner = recorder
  fast_file.parse(File.read(fastfile), fastfile)
  fast_file.define_singleton_method(:sh) { |*command, log:| shell.call(*command, log: log) }
  fast_file
end

with_github_environment = lambda do |&block|
  Tempfile.create('github_env') do |file|
    ENV['GITHUB_ENV'] = file.path
    block.call(file)
  ensure
    ENV.delete('GITHUB_ENV')
  end
end

created_keychain = lambda do |recorder|
  options = recorder.options(:create_keychain)
  assert_equal 32, options[:password].length
  assert_equal(
    {
      path: keychain_path,
      password: options[:password],
      unlock: true,
      timeout: 21_600,
      lock_after_timeout: true,
      add_to_search_list: true,
      default_keychain: false,
    },
    options,
  )
  options[:password]
end

lanes = load_fastfile.call(ActionRecorder.new, RecordingRunner.new).runner.available_lanes
['mac signing', 'mac signing_setup', 'ios signing', 'ios signing_setup'].each do |lane|
  assert_includes lanes, lane
end

with_github_environment.call do |environment_file|
  recorder = ActionRecorder.new
  shell = RecordingRunner.new(identities)
  load_fastfile.call(recorder, shell).runner.execute(:signing, :mac, { keychain: keychain_path })

  assert_equal %i[default_platform create_keychain match], recorder.names
  password = created_keychain.call(recorder)
  assert_equal(
    {
      type: 'developer_id',
      platform: 'macos',
      skip_provisioning_profiles: true,
      readonly: true,
      keychain_name: keychain_path,
      keychain_password: password,
      **storage,
    },
    recorder.options(:match),
  )
  assert_equal(
    [RecordingRunner::Call.new(command: ['security', 'find-identity', '-v', '-p', 'codesigning', keychain_path], log: true)],
    shell.calls,
  )
  assert_equal "APPLE_SIGNING_IDENTITY=#{identity_hash}\n", File.read(environment_file.path)
end

recorder = ActionRecorder.new
shell = RecordingRunner.new
load_fastfile.call(recorder, shell).runner.execute(:signing_setup, :mac)
assert_equal %i[default_platform match], recorder.names
assert_equal(
  {
    type: 'developer_id',
    platform: 'macos',
    skip_provisioning_profiles: true,
    readonly: false,
    renew_expired_certs: true,
    **storage,
  },
  recorder.options(:match),
)
assert_equal [], shell.calls

with_github_environment.call do |environment_file|
  Tempfile.create(['profile', '.mobileprovision'], binmode: true) do |profile_file|
    profile_file.write('mobileprovision')
    profile_file.flush

    recorder = ActionRecorder.new(match: ->(_options) { ENV[profile_variable] = profile_file.path })
    shell = RecordingRunner.new(RecordingRunner.writing(certificate), '')
    load_fastfile.call(recorder, shell).runner.execute(:signing, :ios, { keychain: keychain_path })

    assert_equal %i[default_platform create_keychain match], recorder.names
    password = created_keychain.call(recorder)
    assert_equal(
      {
        type: 'appstore',
        platform: 'ios',
        app_identifier: app_identifier,
        readonly: true,
        keychain_name: keychain_path,
        keychain_password: password,
        **storage,
      },
      recorder.options(:match),
    )
    assert_equal 2, shell.calls.length
    assert_equal ['security', 'export', '-k', keychain_path], shell.calls.first.command.first(4)
    assert_equal delete_keychain, shell.calls.last
    assert_equal(
      %w[IOS_CERTIFICATE IOS_CERTIFICATE_PASSWORD IOS_MOBILE_PROVISION],
      File.readlines(environment_file.path).map { |line| line.split('=', 2).first },
    )
  ensure
    ENV.delete(profile_variable)
  end
end

failures = {
  'match' => [{ match: ->(_options) { raise 'match failed' } }, RuntimeError, []],
  'missing profile' => [{}, KeyError, []],
  'security export' => [{ match: ->(_options) { ENV[profile_variable] = File.expand_path('fastfile_test.rb', __dir__) } }, RuntimeError, [RuntimeError.new('security export failed')]],
}
failures.each do |name, (responses, error, shell_responses)|
  with_github_environment.call do |environment_file|
    recorder = ActionRecorder.new(responses)
    shell = RecordingRunner.new(*shell_responses, '')
    assert_raises(error) do
      load_fastfile.call(recorder, shell).runner.execute(:signing, :ios, { keychain: keychain_path })
    end

    assert_equal delete_keychain, shell.calls.last
    assert_equal shell_responses.length + 1, shell.calls.length
    assert_equal '', File.read(environment_file.path)
  ensure
    ENV.delete(profile_variable)
  end
  puts "ios signing deleted its keychain after a #{name} failure"
end

recorder = ActionRecorder.new
shell = RecordingRunner.new
load_fastfile.call(recorder, shell).runner.execute(:signing_setup, :ios)
assert_equal %i[default_platform produce match], recorder.names
assert_equal(
  { app_identifier: app_identifier, app_name: 'Zone', skip_itc: true, team_id: team },
  recorder.options(:produce),
)
assert_equal(
  {
    type: 'appstore',
    platform: 'ios',
    app_identifier: app_identifier,
    readonly: false,
    renew_expired_certs: true,
    **storage,
  },
  recorder.options(:match),
)
assert_equal [], shell.calls

puts 'fastfile_test passed'
