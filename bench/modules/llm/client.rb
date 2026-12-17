# The llm benchmark in Ruby: net/http (keeps the connection) and json. `client.rb URL calls N` or `client.rb URL stream`.
require "net/http"
require "json"
url, mode = ARGV[0], ARGV[1]
uri = URI(url + "/v1/messages")
HEADERS = { "content-type" => "application/json", "x-api-key" => "bench", "anthropic-version" => "2026-10-21" }
def body(prompt, stream)
  b = { model: "claude-opus-5-5", max_tokens: 16000, messages: [{ role: "user", content: prompt }] }
  b[:stream] = true if stream
  JSON.generate(b)
end
Net::HTTP.start(uri.host, uri.port) do |http|
  if mode == "calls"
    total = 0
    ARGV[2].to_i.times do
      r = http.post(uri.path, body("Say hello.", false), HEADERS)
      abort "status #{r.code}" unless r.code == "200"
      v = JSON.parse(r.body)
      text = v["content"].select { |b| b["type"] == "text" }.map { |b| b["text"] }.join
      total += text.bytesize + v["usage"]["output_tokens"]
    end
    puts total
  else
    parts, counted, out, rest = [], 0, 0, +""
    line = lambda do |l|
      return unless l.start_with?("data:")
      v = JSON.parse(l[5..])
      if v["type"] == "content_block_delta" && v["delta"]["type"] == "text_delta"
        parts << v["delta"]["text"]
        counted += v["delta"]["text"].bytesize
      elsif v["type"] == "message_delta"
        out = v["usage"]["output_tokens"]
      elsif v["type"] == "error"
        abort v["error"]["message"]
      end
    end
    req = Net::HTTP::Post.new(uri.path, HEADERS)
    req.body = body("Write a long text.", true)
    http.request(req) do |r|
      r.read_body do |chunk|
        lines = (rest + chunk).split("\n", -1)
        rest = lines.pop
        lines.each(&line)
      end
    end
    line.call(rest)
    puts counted + parts.join.bytesize + out
  end
end
