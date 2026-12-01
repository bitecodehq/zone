# frozen_string_literal: true

require_relative 'signing_identity'

class Keychain
  def initialize(path:, runner:)
    @path = path
    @runner = runner
  end

  def identity(kind)
    output = @runner.call('security', 'find-identity', '-v', '-p', 'codesigning', @path, log: true)
    SigningIdentity.find(output, kind: kind)
  end

  def export_identities(password:, destination:)
    @runner.call(
      'security', 'export',
      '-k', @path,
      '-t', 'identities',
      '-f', 'pkcs12',
      '-P', password,
      '-o', destination,
      log: false,
    )
  end

  def delete
    @runner.call('security', 'delete-keychain', @path, log: true)
  end
end
