Write a program that wraps and justifies text.

The first argument is the width W (a number from 10 to 200). Standard input is text: paragraphs are separated by one
or more blank lines (lines with nothing or only whitespace), and words are the runs of characters that are not
spaces, tabs, carriage returns or line breaks. Words are counted in bytes.

Fill each paragraph greedily: a line takes as many of the next words as fit into W characters with one space
between them. A word longer than W stands alone on its line.

Then justify every line of a paragraph except its last line: add spaces between the words so that the line is
exactly W characters long. The gaps differ by at most one space, and the wider gaps come first (leftmost). A line
with a single word, and the last line of a paragraph, keep one space between words and no spaces at the end.

Print the paragraphs separated by one empty line. Text without words prints nothing.
