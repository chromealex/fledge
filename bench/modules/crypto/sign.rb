# Ed25519: 20,000 messages signed and verified, and each checked against a changed message.
require "openssl"
key = OpenSSL::PKey.generate_key("ED25519")
good = 0
20000.times do |i|
  m = "message #{i}"
  sig = key.sign(nil, m)
  good += 1 if key.verify(nil, sig, m) && !key.verify(nil, sig, m + ".")
end
puts good
