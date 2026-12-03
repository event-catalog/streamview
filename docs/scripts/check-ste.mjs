#!/usr/bin/env node
// Checks the documentation text against the rules in ../AGENTS.md that a program can check:
// sentence length, contractions, dashes, British spelling, and words that we do not use.
// It does not replace a person who reads the page. It has no dependencies.
//
//   node scripts/check-ste.mjs [directory]
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join, relative, dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const start = process.argv[2] ? resolve(process.argv[2]) : join(root, 'src/content/docs');

const MAX_WORDS = 25;         // a description
const MAX_STEP_WORDS = 20;    // a step in a numbered list

const CONTRACTION = /\b[a-z]+n't\b|\b[a-z]+'(?:re|ve|ll|d|m)\b|\b(?:it|that|there|what|let|here|who|he|she)'s\b/i;
const BRITISH = /\b(?:colours?|coloured|behaviours?|licence|centre|favour\w*|grey|whilst|catalogue\w*|labelled|cancelled|travelled|(?:organis|recognis|initialis|customis|normalis|serialis|synchronis|visualis|summaris|optimis|authoris|categoris|minimis|maximis|prioritis|standardis|utilis|analys|realis|specialis)(?:e|ed|es|ing|ation)s?)\b/i;
const BANNED = [
  [/\be\.g\./i, 'write "for example", not "e.g."'],
  [/\bi\.e\./i, 'write "that is", not "i.e."'],
  // `streamview docs` is the name of a command.
  [/(?<!streamview )\bdocs\b/i, 'write "documentation", not "docs"'],
  [/\bpeople\b/i, 'write "persons", not "people"'],
  [/\bsimply\b/i, 'do not use "simply"'],
  [/\bjust\b/i, 'do not use "just"'],
  [/\beas(?:y|ily|ier)\b/i, 'do not use "easy" or "easily"'],
  [/\bunder the hood\b/i, 'do not use the idiom "under the hood"'],
];

function files(directory) {
  return readdirSync(directory).flatMap((name) => {
    const path = join(directory, name);
    if (statSync(path).isDirectory()) return files(path);
    return /\.mdx?$/.test(name) ? [path] : [];
  });
}

// Removes what is not prose. Code becomes one word, so that the sentence stays a sentence.
function plain(text) {
  return text
    .replace(/!\[([^\]]*)\]\([^)]*\)/g, '$1')        // images: keep the alt text
    .replace(/\[([^\]]*)\]\([^)]*\)/g, '$1')         // links: keep the text
    .replace(/`[^`]*`/g, 'CODE')
    .replace(/<[^>]+>/g, ' ')
    .replace(/https?:\/\/\S+/g, 'URL')
    .replace(/\*\*|__|(?<![\w*])\*(?=\S)|(?<=\S)\*(?![\w*])/g, '')
    .trim();
}

// The blocks of prose in one file: { line, text, step }.
function blocks(source) {
  const lines = source.split('\n'), found = [];
  let at = 0, paragraph = null;
  const close = () => { if (paragraph) { found.push(paragraph); paragraph = null; } };

  if (lines[0] === '---') {
    for (at = 1; at < lines.length && lines[at] !== '---'; at++) {
      const field = lines[at].match(/^(title|description):\s*(.*)$/);
      if (field) found.push({ line: at + 1, text: field[2].replace(/^["']|["']$/g, ''), step: false });
    }
    at++;
  }
  let fence = null;
  for (; at < lines.length; at++) {
    const line = lines[at], number = at + 1;
    const mark = line.match(/^\s*(```+|~~~+)/);
    if (mark) { close(); fence = fence ? null : mark[1]; continue; }
    if (fence) continue;
    if (/^\s*$/.test(line) || /^\s*:::/.test(line) || /^(import|export) /.test(line)) { close(); continue; }
    if (/^\s*\|/.test(line)) {
      close();
      if (/^\s*\|[\s:|-]+\|\s*$/.test(line)) continue;            // the separator row
      for (const cell of line.split('|')) if (cell.trim()) found.push({ line: number, text: cell, step: false });
      continue;
    }
    const heading = line.match(/^#{1,6}\s+(.*)$/);
    if (heading) { close(); found.push({ line: number, text: heading[1], step: false }); continue; }
    const item = line.match(/^\s*(\d+\.|[-*+])\s+(.*)$/);
    if (item) { close(); paragraph = { line: number, text: item[2], step: /\d/.test(item[1]) }; continue; }
    if (paragraph) paragraph.text += ' ' + line.trim();
    else paragraph = { line: number, text: line.trim(), step: false };
  }
  close();
  return found;
}

const sentences = (text) => text.split(/(?<=[.!?])\s+(?=[A-Z0-9"'(`]|CODE|URL)/).map((part) => part.trim()).filter(Boolean);
const words = (sentence) => sentence.split(/\s+/).filter((word) => /[A-Za-z0-9]/.test(word)).length;

let problems = 0, checked = 0;
const report = (file, line, message, sentence) => {
  problems++;
  console.log(`${relative(root, file)}:${line}  ${message}\n    ${sentence.length > 160 ? sentence.slice(0, 157) + '...' : sentence}`);
};

for (const file of files(start)) {
  checked++;
  for (const block of blocks(readFileSync(file, 'utf8'))) {
    const text = plain(block.text);
    for (const sentence of sentences(text)) {
      const count = words(sentence), limit = block.step ? MAX_STEP_WORDS : MAX_WORDS;
      if (count > limit) report(file, block.line, `${count} words (the maximum is ${limit}${block.step ? ' for a step' : ''})`, sentence);
      if (CONTRACTION.test(sentence)) report(file, block.line, 'contraction', sentence);
      if (/—/.test(sentence) || /\s–\s/.test(sentence) || /\s--\s/.test(sentence)) report(file, block.line, 'dash: write two sentences, or use a comma or a colon', sentence);
      const british = sentence.match(BRITISH);
      if (british) report(file, block.line, `British spelling: "${british[0]}"`, sentence);
      for (const [pattern, message] of BANNED) if (pattern.test(sentence)) report(file, block.line, message, sentence);
    }
  }
}

if (problems) {
  console.log(`\n${problems} problem${problems === 1 ? '' : 's'} in ${checked} files. The rules are in AGENTS.md.`);
  process.exit(1);
}
console.log(`check-ste: ${checked} files, no problems.`);
