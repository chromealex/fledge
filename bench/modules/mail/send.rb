# Sends N messages to the SMTP server at URL with Net::SMTP, over one connection. Usage: ruby send.rb URL N
require "net/smtp"
require "time"
host, port = ARGV[0].delete_prefix("smtp://").split(":")
n = ARGV[1].to_i
Net::SMTP.start(host, port.to_i) do |s|
  n.times do |i|
    msg = "From: me@example.com\r\nTo: you@example.com\r\nSubject: Report #{i}\r\nDate: #{Time.now.rfc2822}\r\n\r\nHello,\r\nthe numbers are in.\r\n"
    s.send_message(msg, "me@example.com", "you@example.com")
  end
end
puts n
