# frozen_string_literal: true

require_relative '../signing'
require_relative 'assertions'

error = assert_raises(ArgumentError) { Signing.team_id({}) }
assert_includes error.message, Signing::TEAM_VARIABLE

error = assert_raises(ArgumentError) { Signing.team_id({ Signing::TEAM_VARIABLE => '' }) }
assert_includes error.message, Signing::TEAM_VARIABLE

assert_equal 'ABCDE12345', Signing.team_id({ Signing::TEAM_VARIABLE => 'ABCDE12345' })

assert_equal 'bitecode-zone-signing', Signing.bucket({})
assert_equal 'bitecode-zone-signing', Signing.bucket({ Signing::BUCKET_VARIABLE => '' })
assert_equal 'other-bucket', Signing.bucket({ Signing::BUCKET_VARIABLE => 'other-bucket' })

assert_equal(
  {
    storage_mode: 's3',
    s3_bucket: 'bitecode-zone-signing',
    s3_region: 'ap-southeast-2',
    team_id: 'ABCDE12345',
  },
  Signing.storage({ Signing::TEAM_VARIABLE => 'ABCDE12345' }),
)
assert_equal 'other-bucket', Signing.storage(
  { Signing::TEAM_VARIABLE => 'ABCDE12345', Signing::BUCKET_VARIABLE => 'other-bucket' },
)[:s3_bucket]
assert_raises(ArgumentError) { Signing.storage({}) }

puts 'signing_test passed'
