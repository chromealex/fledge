// Ed25519: 20,000 messages signed and verified, and each checked against a changed message.
const crypto = require("node:crypto");
const { publicKey, privateKey } = crypto.generateKeyPairSync("ed25519");
let good = 0;
for (let i = 0; i < 20000; i++) {
  const m = Buffer.from(`message ${i}`);
  const sig = crypto.sign(null, m, privateKey);
  if (crypto.verify(null, m, publicKey, sig) && !crypto.verify(null, Buffer.from(`message ${i}.`), publicKey, sig)) good++;
}
console.log(good);
