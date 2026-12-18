// Grade book: reads scores, computes averages and letter grades per student and course, reports outliers.
using System;
using System.Collections.Generic;
using System.Linq;

record Score(string Student, string Course, int Points);

class GradeException : Exception
{
    public GradeException(string message) : base(message) { }
}

class Student
{
    public string Name { get; }
    public List<Score> Scores { get; } = new List<Score>();
    public Student(string name) { Name = name; }

    public double Average => Scores.Count == 0 ? 0 : Scores.Average(s => s.Points);

    public string Letter()
    {
        var avg = Average;
        if (avg >= 90) return "A";
        if (avg >= 80) return "B";
        if (avg >= 70) return "C";
        if (avg >= 60) return "D";
        return "F";
    }
}

static class Program
{
    const string Input = @"ana;math;93
ana;physics;88
ben;math;71
ben;physics;64
ben;art;99
cleo;math;58
cleo;art;101
cleo;physics;66
dan;math;-3
dan;art;85
eve;math;90
eve;physics;95
eve;art;79";

    static Score Parse(string line)
    {
        var parts = line.Split(';');
        if (parts.Length != 3) throw new GradeException($"bad line '{line}'");
        if (!int.TryParse(parts[2], out var points)) throw new GradeException($"bad number in '{line}'");
        if (points < 0 || points > 100) throw new GradeException($"{parts[0]}: {points} is out of range");
        return new Score(parts[0], parts[1], points);
    }

    static void Main()
    {
        var students = new Dictionary<string, Student>();
        var rejected = 0;
        foreach (var line in Input.Split('\n'))
        {
            try
            {
                var s = Parse(line.Trim());
                if (!students.TryGetValue(s.Student, out var st))
                {
                    st = new Student(s.Student);
                    students[s.Student] = st;
                }
                st.Scores.Add(s);
            }
            catch (GradeException e)
            {
                rejected++;
                Console.WriteLine($"rejected: {e.Message}");
            }
        }

        foreach (var st in students.Values.OrderByDescending(s => s.Average).ThenBy(s => s.Name))
        {
            var best = st.Scores.OrderByDescending(s => s.Points).First();
            Console.WriteLine($"{st.Name,-5} avg {Math.Round(st.Average)} grade {st.Letter()} best {best.Course} ({best.Points})");
        }

        var all = students.Values.SelectMany(s => s.Scores).ToList();
        var courses = all.GroupBy(s => s.Course).OrderBy(g => g.Key);
        foreach (var g in courses)
        {
            var top = g.OrderByDescending(s => s.Points).ThenBy(s => s.Student).First();
            Console.WriteLine($"{g.Key}: {g.Count()} scores, max {g.Max(s => s.Points)} by {top.Student}, min {g.Min(s => s.Points)}");
        }

        var passing = students.Values.Count(s => s.Letter() != "F");
        var honors = string.Join(", ", students.Values.Where(s => s.Average >= 85).Select(s => s.Name).OrderBy(n => n));
        Console.WriteLine($"passing {passing} of {students.Count}, honors: {honors}");
        Console.WriteLine($"rejected {rejected}, scores {all.Count}, sum {all.Sum(s => s.Points)}");
    }
}
