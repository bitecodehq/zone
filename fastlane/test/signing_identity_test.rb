# frozen_string_literal: true

require_relative '../signing_identity'
require_relative 'assertions'

developer_id = 'Developer ID Application: Bitecode Pty Ltd (ABCDE12345)'
distribution = 'Apple Distribution: Bitecode Pty Ltd (ABCDE12345)'
development = 'Apple Development: Someone (FGHIJ67890)'

output = <<~OUTPUT
  1) 0123456789ABCDEF0123456789ABCDEF01234567 "#{distribution}"
  2) 89ABCDEF0123456789ABCDEF0123456789ABCDEF "#{developer_id}"
  3) FEDCBA9876543210FEDCBA9876543210FEDCBA98 "#{development}"
     3 valid identities found
OUTPUT

assert_equal developer_id, SigningIdentity.find(output, kind: SigningIdentity::DEVELOPER_ID)
assert_equal distribution, SigningIdentity.find(output, kind: 'Apple Distribution')

error = assert_raises(RuntimeError) do
  SigningIdentity.find("     0 valid identities found\n", kind: SigningIdentity::DEVELOPER_ID)
end
assert_includes error.message, SigningIdentity::DEVELOPER_ID

without_developer_id = <<~OUTPUT
  1) 0123456789ABCDEF0123456789ABCDEF01234567 "#{distribution}"
     1 valid identities found
OUTPUT
assert_raises(RuntimeError) { SigningIdentity.find(without_developer_id, kind: SigningIdentity::DEVELOPER_ID) }

second_developer_id = 'Developer ID Application: Bitecode Pty Ltd (KLMNO13579)'
several = <<~OUTPUT
  1) 89ABCDEF0123456789ABCDEF0123456789ABCDEF "#{developer_id}"
  2) 0123456789ABCDEF0123456789ABCDEF01234567 "#{second_developer_id}"
     2 valid identities found
OUTPUT
error = assert_raises(RuntimeError) { SigningIdentity.find(several, kind: SigningIdentity::DEVELOPER_ID) }
assert_includes error.message, developer_id
assert_includes error.message, second_developer_id

puts 'signing_identity_test passed'
