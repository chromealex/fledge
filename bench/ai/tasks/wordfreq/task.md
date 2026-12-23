Write a program that prints the most frequent words of a text.

The text comes on standard input. A word is a longest run of ASCII letters (`a`-`z`, `A`-`Z`); everything else
separates words. Words are counted without case: `The` and `the` are the same word, printed in lower case.

The first argument is a number N (1 or more). Print the N most frequent words, one per line, as the word, a space
and its count. More frequent words come first; words with the same count come in alphabetical order. If the text has
fewer than N different words, print all of them. A text without words prints nothing.
