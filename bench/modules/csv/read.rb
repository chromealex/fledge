require "csv"

Sale = Struct.new(:id, :name, :city, :amount, :qty, :date, :note)

sales = CSV.foreach(ARGV[0] + "/sales.csv", headers: true).map do |r|
  Sale.new(r["id"].to_i, r["name"], r["city"], r["amount"].to_f, r["qty"].to_i, r["date"], r["note"].to_s)
end
cents = sales.sum { |s| (s.amount * 100 + 0.5).floor }
puts "#{sales.size} #{cents} #{sales.sum(&:qty)}"
