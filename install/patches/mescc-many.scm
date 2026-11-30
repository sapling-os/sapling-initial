(define-module (mescc-many)
  #:use-module (srfi srfi-1)
  #:use-module (mes guile)
  #:use-module (mes misc)
  #:use-module (mescc)
  #:export (mescc-many:main))

(cond-expand
 (mes
  (mes-use-module (mes guile))
  (mes-use-module (mes misc))
  (mes-use-module (mes getopt-long))
  (mes-use-module (mes display))
  (mes-use-module (mescc)))
 (guile
  (define-macro (mes-use-module . rest) #t)))

(define (split-on-dash-dash args)
  (let loop ((a args) (group '()) (groups '()))
    (cond ((null? a)
           (reverse (if (null? group) groups (cons (reverse group) groups))))
          ((equal? (car a) "--")
           (loop (cdr a) '() (if (null? group) groups (cons (reverse group) groups))))
          (else (loop (cdr a) (cons (car a) group) groups)))))

(define (mescc:main* args)
  (mescc:main (cons "mescc" args)))

(define (mescc-many:main args)
  (let ((groups (split-on-dash-dash (if (pair? args) (cdr args) args))))
    (if (null? groups)
        (mescc:main args)
        (let loop ((n 0) (groups groups))
          (if (pair? groups)
              (begin
                (stderr "mescc-many: group ~a/~a\n"
                        (+ n 1) (+ n (length groups)))
                (mescc:main* (car groups))
                (loop (+ n 1) (cdr groups))))))))

(define main mescc-many:main)
