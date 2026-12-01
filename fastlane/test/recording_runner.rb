# frozen_string_literal: true

class RecordingRunner
  Call = Struct.new(:command, :log, keyword_init: true)
  OUTPUT_FLAG = '-o'

  attr_reader :calls

  def self.writing(content)
    lambda do |command|
      File.binwrite(command[command.index(OUTPUT_FLAG) + 1], content)
      ''
    end
  end

  def initialize(*responses)
    @responses = responses
    @calls = []
  end

  def call(*command, log:)
    @calls << Call.new(command: command, log: log)
    raise "Unexpected command #{command.inspect}" if @responses.empty?

    response = @responses.shift
    raise response if response.is_a?(Exception)

    response.respond_to?(:call) ? response.call(command) : response
  end

  def logged
    @calls.select(&:log)
  end
end
