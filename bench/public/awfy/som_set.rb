# Ruby 4 predefines Set. Havlak needs the suite's own class and its Vector storage.
# This runs only inside the Ruby benchmark process, before som.rb is loaded.
Object.send(:remove_const, :Set) if Object.const_defined?(:Set, false)
