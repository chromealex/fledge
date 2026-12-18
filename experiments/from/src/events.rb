# Event scheduler: books rooms for events, detects clashes, and prints a daily agenda per room.
class BookingError < StandardError; end

Event = Struct.new(:title, :room, :day, :start, :finish, :people) do
  def length
    finish - start
  end

  def overlaps?(other)
    room == other.room && day == other.day && start < other.finish && other.start < finish
  end

  def to_s
    format("%02d:00-%02d:00 %s (%d)", start, finish, title, people)
  end
end

class Scheduler
  ROOMS = { "red" => 8, "blue" => 20, "green" => 4 }.freeze

  attr_reader :events, :rejected

  def initialize
    @events = []
    @rejected = []
  end

  def book(title, room, day, start, finish, people)
    raise BookingError, "no room #{room}" unless ROOMS.key?(room)
    raise BookingError, "#{title}: ends before it starts" if finish <= start
    if people > ROOMS[room]
      raise BookingError, "#{title}: #{people} people do not fit in #{room}"
    end
    ev = Event.new(title, room, day, start, finish, people)
    clash = @events.find { |e| e.overlaps?(ev) }
    raise BookingError, "#{title} clashes with #{clash.title}" if clash
    @events << ev
    ev
  rescue BookingError => e
    @rejected << e.message
    nil
  end

  def agenda(day)
    @events.select { |e| e.day == day }.group_by(&:room).sort.map do |room, evs|
      [room, evs.sort_by(&:start)]
    end
  end

  def usage
    totals = Hash.new(0)
    @events.each { |e| totals[e.room] += e.length }
    totals
  end
end

s = Scheduler.new
s.book("standup", "red", :mon, 9, 10, 6)
s.book("design review", "blue", :mon, 10, 12, 12)
s.book("lunch talk", "blue", :mon, 11, 13, 15)
s.book("1:1", "green", :mon, 9, 10, 2)
s.book("planning", "red", :tue, 9, 11, 10)
s.book("planning", "blue", :tue, 9, 11, 10)
s.book("retro", "red", :tue, 16, 15, 5)
s.book("party", "roof", :fri, 18, 22, 40)
s.book("interview", "green", :tue, 14, 15, 3)
s.book("all hands", "blue", :tue, 15, 16, 20)

%i[mon tue].each do |day|
  puts "#{day}:"
  s.agenda(day).each do |room, evs|
    puts "  #{room}: " + evs.map(&:to_s).join(", ")
  end
end

puts "rejected:"
s.rejected.each_with_index { |msg, i| puts "  #{i + 1}. #{msg}" }

usage = s.usage
busiest = usage.max_by { |room, hours| [hours, room] }
puts "hours: " + usage.sort.map { |room, h| "#{room}=#{h}" }.join(" ")
puts "busiest room: #{busiest[0]} (#{busiest[1]}h)"
people = s.events.sum(&:people)
big = s.events.count { |e| e.people >= 10 }
puts "#{s.events.size} events, #{people} seats, #{big} big"
