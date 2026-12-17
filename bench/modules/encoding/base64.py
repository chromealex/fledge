# Base64 of 32 MB and back; prints the length of the text and whether the bytes came back.
import base64, sys

data = open(sys.argv[1] + "/data.bin", "rb").read()
text = base64.b64encode(data)
back = base64.b64decode(text)
print(len(text))
print("true" if back == data else "false")
