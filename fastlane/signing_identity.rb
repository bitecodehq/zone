# frozen_string_literal: true

class SigningIdentity
  DEVELOPER_ID = 'Developer ID Application'
  LINE = /^\s*\d+\)\s+\h+\s+"(?<name>[^"]+)"/

  def self.find(output, kind:)
    names = output.each_line.filter_map { |line| line.match(LINE)&.[](:name) }
    matches = names.select { |name| name.start_with?(kind) }

    raise "No valid \"#{kind}\" signing identity found" if matches.empty?
    raise "Found #{matches.length} \"#{kind}\" signing identities, expected one: #{matches.join(', ')}" if matches.length > 1

    matches.first
  end
end
