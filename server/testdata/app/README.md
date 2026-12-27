# The stand-in provider's keys

`signing-key.der` and `another-key.der` are RSA keys (PKCS#8) made on 2026-12-24 for the tests of the sign-in: the
stand-in for Google and Microsoft signs its tokens with the first, and a token signed with the second is one that no
provider signed. No provider, no server and no person ever had either, and nothing but the tests reads them.
