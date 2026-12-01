# frozen_string_literal: true

class GithubEnvironment
  VARIABLE = 'GITHUB_ENV'
  MASK_COMMAND = '::add-mask::'

  def initialize(path:, output: $stdout)
    @path = path
    @output = output
  end

  def export(name, value, secret:)
    raise ArgumentError, "#{name} must not be empty" if value.nil? || value.empty?
    raise ArgumentError, "#{name} must be a single line" if value.match?(/[\r\n]/)

    if secret
      @output.write("#{MASK_COMMAND}#{value}\n")
      @output.flush
    end
    File.open(@path, 'a') { |file| file.write("#{name}=#{value}\n") }
  end
end
