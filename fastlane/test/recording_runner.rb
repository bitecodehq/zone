# frozen_string_literal: true

class RecordingRunner
  Call = Struct.new(:command, :log, keyword_init: true)
  OUTPUT_FLAG = '-o'

  attr_reader :calls

  def initialize(identities: '', certificate: 'certificate', failure: nil)
    @identities = identities
    @certificate = certificate
    @failure = failure
    @calls = []
  end

  def call(*command, log:)
    @calls << Call.new(command: command, log: log)
    raise @failure if @failure

    return @identities if command[1] == 'find-identity'

    File.binwrite(command[command.index(OUTPUT_FLAG) + 1], @certificate)
    ''
  end

  def logged
    @calls.select(&:log)
  end
end
