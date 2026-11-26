(function () {
  function registerGraft(hljs) {
    hljs.registerLanguage('graft', function (hljs) {
      const COMMENT = hljs.COMMENT(';', '$');

      const SEMVER_REF = {
        className: 'subst',
        begin: /\{\d+\}/
      };

      const URL = {
        className: 'link',
        begin: /(?:git\+|hg\+|svn\+)?(?:https?|ftp|git|ssh|file):\/\/[^;\s]+/,
        contains: [SEMVER_REF]
      };

      const VERSION_OP = {
        className: 'operator',
        begin: /(?:<=|>=|!=|==|~=|~|\^|<|>|=)/
      };

      const VERSION = {
        className: 'number',
        begin: /\b\d+(?:\.\d+)*(?:-[a-zA-Z0-9._-]+)?/
      };

      const KEYWORD = {
        className: 'keyword',
        begin: /\bauto\b/
      };

      const HASH_ALGO = {
        className: 'built_in',
        begin: /\b(?:sha256|sha512|sha384|sha224|sha1|md5|blake2b|blake2s)\b/
      };

      const SECTION_END = /\n(?=[ \t]*@)/;

      const METADATA_SECTION = {
        begin: /[ \t]*@metadata\b/,
        end: SECTION_END,
        returnBegin: true,
        contains: [
          { begin: /[ \t]*@metadata\b/, className: 'section' },
          COMMENT,
          {
            begin: /^[ \t]*version[ \t]*:/,
            end: /$/,
            returnBegin: true,
            contains: [
              { begin: /^[ \t]*version/, className: 'attr' },
              { begin: /:/, className: 'punctuation' },
              KEYWORD,
              VERSION_OP,
              VERSION,
              COMMENT
            ]
          },
          {
            begin: /^[ \t]*license[ \t]*:/,
            end: /$/,
            returnBegin: true,
            contains: [
              { begin: /^[ \t]*license/, className: 'attr' },
              { begin: /:/, className: 'punctuation' },
              COMMENT,
              { begin: /[^;\n]+/, className: 'literal' }
            ]
          },
          {
            begin: /^[ \t]*[a-zA-Z0-9_-]+[ \t]*:/,
            end: /$/,
            returnBegin: true,
            contains: [
              { begin: /^[ \t]*[a-zA-Z0-9_-]+/, className: 'attr' },
              { begin: /:/, className: 'punctuation' },
              URL,
              SEMVER_REF,
              COMMENT,
              { begin: /[^;\n]+/, className: 'string' }
            ]
          }
        ]
      };

      const SOURCE_SECTION = {
        begin: /[ \t]*@source\b/,
        end: SECTION_END,
        returnBegin: true,
        contains: [
          { begin: /[ \t]*@source\b/, className: 'section' },
          COMMENT,
          {
            begin: /^[ \t]*[a-zA-Z0-9_-]+[ \t]*:/,
            end: /$/,
            returnBegin: true,
            contains: [
              { begin: /^[ \t]*[a-zA-Z0-9_-]+/, className: 'attr' },
              { begin: /:/, className: 'punctuation' },
              URL,
              SEMVER_REF,
              KEYWORD,
              HASH_ALGO,
              COMMENT,
              { begin: /[^;\n]+/, className: 'string' }
            ]
          }
        ]
      };

      const DEPS_SECTION = {
        begin: /[ \t]*@(?:deps|makedeps)\b/,
        end: SECTION_END,
        returnBegin: true,
        contains: [
          { begin: /[ \t]*@(?:deps|makedeps)\b/, className: 'section' },
          COMMENT,
          { begin: /^[ \t]*[a-zA-Z0-9._+-]+/, className: 'function' },
          VERSION_OP,
          VERSION
        ]
      };

      const BOOTSTRAP_SECTION = {
        begin: /[ \t]*@bootstrapdeps\b/,
        end: SECTION_END,
        returnBegin: true,
        contains: [
          { begin: /[ \t]*@bootstrapdeps\b/, className: 'section' },
          COMMENT,
          {
            begin: /^[ \t]*\[[^\]]+\]/,
            className: 'literal'
          },
          { begin: /[a-zA-Z0-9._+-]+/, className: 'function' },
          VERSION_OP,
          VERSION
        ]
      };

      const BASH_SECTION = {
        begin: /[ \t]*@(?:prepare|build|install)\b/,
        end: SECTION_END,
        returnBegin: true,
        contains: [
          {
            begin: /[ \t]*@(?:prepare|build|install)\b.*$/,
            returnBegin: true,
            contains: [
              { begin: /[ \t]*@(?:prepare|build|install)\b/, className: 'section' },
              COMMENT
            ]
          },
          {
            begin: /^[ \t]*(?!@)/,
            end: SECTION_END,
            subLanguage: 'bash'
          }
        ]
      };

      const GENERIC_SECTION = {
        begin: /[ \t]*@[a-zA-Z0-9_-]+\b/,
        end: SECTION_END,
        returnBegin: true,
        contains: [
          { begin: /[ \t]*@[a-zA-Z0-9_-]+\b/, className: 'section' },
          COMMENT
        ]
      };

      return {
        name: 'Graft',
        aliases: ['graft'],
        case_insensitive: false,
        contains: [
          COMMENT,
          METADATA_SECTION,
          SOURCE_SECTION,
          DEPS_SECTION,
          BOOTSTRAP_SECTION,
          BASH_SECTION,
          GENERIC_SECTION
        ]
      };
    });

    const blocks = document.querySelectorAll('pre code.language-graft, pre code.graft');
    blocks.forEach(function (block) {
      block.textContent = block.textContent;
      block.classList.remove('hljs');
      hljs.highlightBlock(block);
    });
  }

  function init() {
    if (window.hljs) {
      registerGraft(window.hljs);
    }
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', init);
  } else {
    init();
  }
})();
