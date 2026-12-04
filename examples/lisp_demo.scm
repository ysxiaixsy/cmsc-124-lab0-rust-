; input for examples/lisp.trap

(define (square x) (* x x))
(square 12)
(define (fact n) (if (= n 0) 1 (* n (fact (- n 1)))))
(fact 10)
(define (fib n) (if (< n 2) n (+ (fib (- n 1)) (fib (- n 2)))))
(fib 15)

; higher-order functions over lists
(define (map f xs) (if (null? xs) '() (cons (f (car xs)) (map f (cdr xs)))))
(define (filter keep xs)
  (if (null? xs)
      '()
      (if (keep (car xs))
          (cons (car xs) (filter keep (cdr xs)))
          (filter keep (cdr xs)))))
(define (range a b) (if (>= a b) '() (cons a (range (+ a 1) b))))
(map square (range 1 11))
(filter (lambda (n) (= (remainder n 3) 0)) (range 1 31))

; number theory on top of a remainder the host language doesn't have
(define (gcd a b) (if (= b 0) a (gcd b (remainder a b))))
(gcd 1071 462)
(define (prime? n)
  (define (try d)
    (if (> (* d d) n) #t (if (= (remainder n d) 0) #f (try (+ d 1)))))
  (if (< n 2) #f (try 2)))
(filter prime? (range 1 60))

; closures with private state
(define (make-counter)
  (let ((count 0))
    (lambda () (set! count (+ count 1)) count)))
(define tick (make-counter))
(tick)
(tick)
(define tock (make-counter))
(tock)
(tick)

; proper tail calls: this loop runs in constant TrapScript stack
(define (count-down n) (if (= n 0) 'liftoff (count-down (- n 1))))
(count-down 20000)

; a failing expression rolls back every change it made
(define balance 100)
(begin (set! balance 0) (car '()))
balance
(undefined-thing 1 2)
(/ 1 0)
(fact 'ten)
'(done (with nested) lists)
