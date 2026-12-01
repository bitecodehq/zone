# frozen_string_literal: true

class SigningIdentity
  DEVELOPER_ID = 'Developer ID Application'
  LINE = /^\s*\d+\)\s+(?<hash>\h{40})\s+"(?<name>[^"]+)"/

  def self.find(output, kind:)
    matches = output.each_line.filter_map { |line| line.match(LINE) }.select { |match| match[:name].start_with?(kind) }

    raise "No valid \"#{kind}\" signing identity found" if matches.empty?
    if matches.length > 1
      listed = matches.map { |match| "#{match[:hash]} \"#{match[:name]}\"" }.join(', ')
      raise "Found #{matches.length} \"#{kind}\" signing identities, expected one: #{listed}"
    end

    matches.first[:hash]
  end
end
